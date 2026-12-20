//! Il registro delle email dell'ente (Impostazioni → Email inviate): ogni messaggio con stato,
//! tentativi, errore e origine; l'anteprima senza segreti. Ritentare, annullare e rinviare sono in
//! `sent_email_retries`, `sent_email_cancellations` e `sent_email_resends`.

use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::sent_emails::{self as data, SentEmailRow};
use crate::actions::sent_emails::{Resend, preview, resend_mode};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Query;
use crate::models::Message;
use crate::pagination::PageQuery;
use crate::permissions::EMAIL_LOG_MANAGE;
use crate::support::time::to_naive;

pub(crate) const STATUSES: &[&str] = &[
    "queued",
    "sent",
    "failed",
    "bounced",
    "cancelled",
    "skipped",
];

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SentEmailQuery {
    /// `queued`, `sent`, `failed`, `bounced`, `cancelled`, `skipped`.
    #[param(nullable)]
    pub status: Option<String>,
    /// Il tipo (`booking`, `document-email`…), o più d'uno separati da virgola.
    #[param(nullable)]
    pub template: Option<String>,
    /// Testo cercato in destinatario, oggetto e nome della persona.
    #[param(nullable)]
    pub q: Option<String>,
    /// Accodate dal giorno.
    #[param(nullable, value_type = Option<chrono::NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    /// Accodate fino al giorno.
    #[param(nullable, value_type = Option<chrono::NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
}

/// Un tipo d'email presente nel registro, per il filtro.
#[derive(Serialize, utoipa::ToSchema)]
pub struct SentEmailKind {
    pub code: String,
    pub name: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SentEmailPage {
    pub items: Vec<SentEmailRow>,
    /// Righe in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// I tipi presenti nel registro.
    pub kinds: Vec<SentEmailKind>,
}

/// Il tipo d'email come lo legge l'ente: il nome della notifica.
fn kind(locale: &str, template: &str) -> String {
    crate::i18n::t(locale, &format!("notice-{template}-name"), &[])
}

/// Le email dell'ente, dalle più recenti, a pagine e coi filtri. Permesso `email_log.manage`.
#[utoipa::path(get, path = "/sent-emails", tag = "settings", params(SentEmailQuery, PageQuery),
    security(("session" = [])),
    responses((status = 200, body = SentEmailPage),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<SentEmailQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<SentEmailPage>> {
    current.require(EMAIL_LOG_MANAGE).await?;
    crate::actions::ledger::one_of(q.status.as_deref(), STATUSES)?;
    let locale = &current.tenant.default_locale;
    let (rows, total) = data::list(
        &page,
        q.status.as_deref().filter(|s| !s.is_empty()),
        q.template.as_deref().filter(|s| !s.is_empty()),
        q.from.map(to_naive),
        q.to.map(to_naive),
        q.q.as_deref(),
    )
    .await?;
    let templates = data::templates().await?;
    let mut kinds: Vec<SentEmailKind> = templates
        .into_iter()
        .map(|(code,)| SentEmailKind {
            name: kind(locale, &code),
            code,
        })
        .collect();
    kinds.sort_by(|a, b| a.name.cmp(&b.name));
    let items = rows
        .into_iter()
        .map(|c| SentEmailRow {
            kind: kind(locale, &c.row.template),
            ..c.row
        })
        .collect();
    Ok(Json(SentEmailPage {
        items,
        total,
        page: page.page(),
        per_page: page.per_page(),
        kinds,
    }))
}

/// Un'email del registro, con l'anteprima e i rinvii.
#[derive(Serialize, utoipa::ToSchema)]
pub struct SentEmail {
    #[serde(flatten)]
    pub email: SentEmailRow,
    pub locale: String,
    pub error: Option<String>,
    /// Perché non è partita (`skipped`): `suppressed`, `deceased`, `opt_out`.
    pub skip_reason: Option<String>,
    pub last_attempt_at: Option<DateTime<Utc>>,
    pub cancelled_at: Option<DateTime<Utc>>,
    /// Da dove nasce: `booking`, `enrollment`, `fiscal_document`, `estimate`.
    pub source_type: Option<String>,
    pub source_id: Option<Uuid>,
    /// Chi ha chiesto a mano l'ultimo tentativo o il rinvio.
    pub sent_by: Option<String>,
    /// I rinvii fatti da questa email.
    pub resends: Vec<SentEmailRow>,
    /// `copy` (una copia del testo), `document` (si rifà l'invio col PDF), `none` (un link che
    /// valeva una volta, o un riepilogo di quel giorno).
    pub resend: String,
    /// L'email in HTML senza segreti (link, allegato); assente per quelle d'accesso e coi link
    /// segreti, che restano solo nell'email.
    pub preview: Option<String>,
}

/// Un'email del registro. Permesso `email_log.manage`.
#[utoipa::path(get, path = "/sent-emails/{message}", tag = "settings", params(("message" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = SentEmail), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<SentEmail>> {
    current.require(EMAIL_LOG_MANAGE).await?;
    let locale = &current.tenant.default_locale;
    let m = Message::find(id)
        .await?
        .filter(|m| m.channel == "email")
        .ok_or(AppError::NotFound)?;
    let email = data::row(id).await?;
    let resends = data::resends(id).await?;
    let sent_by = data::sent_by(id).await?;
    let resend = match resend_mode(&m.template) {
        Resend::Copy => "copy",
        Resend::Document => "document",
        Resend::No => "none",
    };
    let named = |r: SentEmailRow| SentEmailRow {
        kind: kind(locale, &r.template),
        ..r
    };
    Ok(Json(SentEmail {
        email: named(email),
        preview: preview(&m.template, &m.locale, &m.payload).await,
        locale: m.locale,
        error: m.error,
        skip_reason: m.skip_reason,
        last_attempt_at: m.last_attempt_at.map(crate::support::time::to_utc),
        cancelled_at: m.cancelled_at.map(crate::support::time::to_utc),
        source_type: m.source_type,
        source_id: m.source_id,
        sent_by,
        resends: resends.into_iter().map(named).collect(),
        resend: resend.into(),
    }))
}

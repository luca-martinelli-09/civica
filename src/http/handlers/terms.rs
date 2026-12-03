//! Vocabolario configurabile (analisi §15.2): etichette dei termini principali per tutto l'ente
//! o per un'unità, nella lingua dell'ente. Vuoto = vale il termine predefinito dell'interfaccia.

use crate::http::Valid;
use laravel::db;
use laravel::http::{Json, NoContent};
use laravel::model::update as save;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::levels::{self, Level};
use crate::models::{self, TermLabelPolicy};
use crate::sql::Fetch as _;

pub const TERMS: &[&str] = &[
    "section",
    "offer",
    "participant",
    "staff",
    "occurrence",
    "event",
    "space",
];

#[derive(Serialize, utoipa::ToSchema)]
pub struct TermLabel {
    /// Assente = tutto l'ente.
    pub section_id: Option<Uuid>,
    /// `section`, `offer`, `participant`, `staff`, `occurrence`, `event`, `space`.
    pub term: String,
    pub singular: String,
    pub plural: String,
}

/// Etichette personalizzate nella lingua dell'ente. Per ogni account del back-office.
#[utoipa::path(get, path = "/terms", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<TermLabel>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<TermLabel>>> {
    let locale = current.tenant.default_locale.as_str();
    let rows = models::TermLabel::query()
        .order_by(db::raw!("section_id is not null"))
        .order_by(models::TermLabel::section_id)
        .order_by(models::TermLabel::term)
        .get()
        .await?;
    let labels = rows
        .into_iter()
        .filter_map(|row| {
            let label = |i: usize| row.labels.get(locale)?.get(i)?.as_str().map(str::to_owned);
            Some(TermLabel {
                singular: label(0)?,
                plural: label(1)?,
                section_id: row.section_id,
                term: row.term,
            })
        })
        .collect();
    Ok(Json(labels))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TermInput {
    pub section_id: Option<Uuid>,
    pub term: String,
    /// Vuoti entrambi = torna al termine ereditato.
    pub singular: String,
    pub plural: String,
}

/// Imposta o toglie l'etichetta di un termine, per l'ente o per un'unità. Permesso `structure.manage`.
#[utoipa::path(put, path = "/terms", tag = "structure", request_body = TermInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`term.unknown`, `structure.name_required`"),
              (status = 404, body = ErrorBody, description = "`not_found`: unità inesistente")))]
pub async fn update(
    current: CurrentAccount,
    Valid(t): Valid<TermInput>,
) -> laravel::Result<NoContent> {
    if !TERMS.contains(&t.term.as_str()) {
        return Err(AppError::TermUnknown.into());
    }
    let level = if t.section_id.is_some() {
        Level::Unit
    } else {
        Level::Tenant
    };
    levels::allowed("vocabulary", level)?;
    let (singular, plural) = (t.singular.trim(), t.plural.trim());
    current.authorize(TermLabelPolicy::manage, ()).await?;
    let locale = &current.tenant.default_locale;
    if singular.is_empty() && plural.is_empty() {
        // le altre lingue restano; se non ne restano, la riga sparisce
        let row = models::TermLabel::query()
            .filter(models::TermLabel::section_id.eq(t.section_id))
            .filter(models::TermLabel::term.eq(&t.term))
            .first()
            .await?;
        if let Some(mut row) = row {
            let mut labels = row.labels.clone();
            if let Value::Object(by_locale) = &mut labels {
                by_locale.remove(locale);
            }
            if labels.as_object().is_some_and(|l| l.is_empty()) {
                row.delete().await?;
            } else {
                save!(row { labels }).await?;
            }
        }
    } else {
        if singular.is_empty() || plural.is_empty() {
            return Err(AppError::NameRequired.into());
        }
        // SQL: upsert che fonde le lingue nel jsonb (`labels || excluded.labels`)
        crate::sql::query(
            "insert into term_label (section_id, term, labels) values ($1, $2, jsonb_build_object($3::text, jsonb_build_array($4::text, $5::text)))
             on conflict (tenant_id, section_id, term)
             do update set labels = term_label.labels || excluded.labels",
        )
        .bind(t.section_id)
        .bind(&t.term)
        .bind(locale)
        .bind(singular)
        .bind(plural).exec()
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
            _ => e.into(),
        })?;
    }
    Ok(NoContent)
}

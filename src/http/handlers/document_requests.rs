//! Richieste di documenti dal portale (analisi §17.8): la famiglia chiede un attestato di frequenza
//! per un'iscrizione viva, o il riepilogo per il 730 di un anno (delle spese pagate da chi chiede);
//! la segreteria lo approva e il PDF nasce dal suo modello (`attestato-frequenza`, `riepilogo-730`)
//! con il QR della verifica pubblica, o lo respinge con un motivo. Chi ha chiesto riceve un'email.

use crate::http::Query;
use crate::http::Valid;
use axum::http::HeaderMap;
use chrono::{DateTime, NaiveDate, Utc};
use laravel::db::{self, col};
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
use crate::models::{DocumentRequest as Request, DocumentRequestPolicy, RequestStatus};
use crate::pagination::{Page, PageQuery};
use crate::sql::Fetch as _;

const TEMPLATE: &str = "attestato-frequenza";

pub(crate) fn invalid(why: impl Into<String>) -> AppError {
    AppError::RequestInvalid(why.into())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct DocumentRequest {
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub offer_name: Option<String>,
    /// `attendance_certificate` o `tax_summary`.
    pub kind: String,
    /// Anno del riepilogo per il 730.
    pub year: Option<i16>,
    pub purpose: Option<String>,
    /// `requested`, `approved`, `rejected`.
    pub status: String,
    pub rejection_reason: Option<String>,
    pub issued_document_id: Option<Uuid>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
}

pub(crate) const ROWS: &str = "select r.id, r.person_id, p.first_name || ' ' || p.last_name as person_name,
        coalesce(f.name_i18n ->> $1, f.name_i18n ->> 'it') as offer_name, r.kind, r.year, r.purpose, r.status,
        r.rejection_reason, r.issued_document_id, r.created_at
     from document_request r
     join person p on p.tenant_id = r.tenant_id and p.id = r.person_id
     left join enrollment e on e.tenant_id = r.tenant_id and e.id = r.enrollment_id
     left join offer f on f.tenant_id = e.tenant_id and f.id = e.offer_id";

/// L'ordine dell'elenco; `-` davanti per l'inverso.
#[derive(
    Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::prelude::Enum, utoipa::ToSchema,
)]
pub enum DocumentRequestSort {
    #[serde(rename = "person")]
    Person,
    #[serde(rename = "-person")]
    PersonDesc,
    #[serde(rename = "date")]
    Date,
    #[serde(rename = "-date")]
    DateDesc,
    #[serde(rename = "status")]
    Status,
    #[serde(rename = "-status")]
    StatusDesc,
}

impl DocumentRequestSort {
    /// Sulle colonne di `ROWS` (`x`), sempre chiuso da `x.id`, per pagine stabili.
    fn sql(self) -> &'static str {
        match self {
            Self::Person => "lower(x.person_name), x.created_at desc, x.id",
            Self::PersonDesc => "lower(x.person_name) desc, x.created_at desc, x.id",
            Self::Date => "x.created_at, x.id",
            Self::DateDesc => "x.created_at desc, x.id",
            Self::Status => "x.status, x.created_at desc, x.id",
            Self::StatusDesc => "x.status desc, x.created_at desc, x.id",
        }
    }
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DocumentRequestQuery {
    /// `requested`, `approved`, `rejected`; senza, tutte.
    #[param(nullable)]
    pub status: Option<String>,
    /// `attendance` o `tax_summary`.
    pub kind: Option<String>,
    /// Cerca nel nome della persona (ogni parola).
    pub q: Option<String>,
    /// Richieste dal giorno (italiano), compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    /// Richieste fino al giorno (italiano), compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
    /// Ordine; predefinito: quelle in attesa per prime, poi le più recenti.
    #[param(nullable, inline)]
    pub sort: Option<DocumentRequestSort>,
}

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: DocumentRequest,
    total: i64,
}

/// Le richieste di documenti, a pagine. Permesso `person.read`.
#[utoipa::path(get, path = "/document-requests", tag = "documents", params(DocumentRequestQuery, PageQuery),
    security(("session" = [])), responses((status = 200, body = Page<DocumentRequest>),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<DocumentRequestQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Page<DocumentRequest>>> {
    current
        .authorize(DocumentRequestPolicy::view_any, ())
        .await?;
    let order = q.sort.map_or(
        "x.status = 'requested' desc, x.created_at desc, x.id",
        DocumentRequestSort::sql,
    );
    let day = |d: Option<laravel::time::civil::Date>| d.map(crate::support::time::to_naive);
    // SQL: le stesse join di `ROWS`, filtri facoltativi, conteggio a finestra, ordine da un elenco fisso
    let (rows, total) = page
    .fetch(
        |limit, offset| {
    crate::sql::query_built(&format!(
        "select x.*, count(*) over () as total from (
         {ROWS} where ($2::text is null or r.status = $2)
           and ($3::text is null or r.kind = $3)
           and (p.first_name || ' ' || p.last_name) ilike all($4::text[])
           and ($5::date is null or ((r.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date >= $5)
           and ($6::date is null or ((r.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date <= $6)) x
         order by {order}
         limit $7 offset $8"
    ))
    .bind(&current.tenant.default_locale)
    .bind(&q.status)
    .bind(&q.kind)
    .bind(crate::actions::persons::search_words(q.q.as_deref()))
    .bind(day(q.from))
    .bind(day(q.to))
    .bind(limit)
    .bind(offset)
        },
        |r: &Counted| r.total,
    )
    .await?;
    Ok(Json(
        page.wrap(rows.into_iter().map(|r| r.row).collect(), total),
    ))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct DocumentRequestDecision {
    pub approve: bool,
    /// Obbligatorio per respingere.
    pub reason: Option<String>,
}

/// Approva (nasce l'attestato) o respinge una richiesta; chi l'ha fatta riceve un'email.
/// Permesso `person.write`.
#[utoipa::path(post, path = "/document-requests/{document_request}/decision", tag = "documents", params(("document_request" = Uuid, Path)),
    request_body = DocumentRequestDecision, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
// la richiesta si legge bloccata (`for update`) e solo se in attesa: niente binding del modello
pub async fn decide(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(id): Params<Uuid>,
    Valid(d): Valid<DocumentRequestDecision>,
) -> laravel::Result<NoContent> {
    let reason = d
        .reason
        .map(|r| r.trim().to_owned())
        .filter(|r| !r.is_empty());
    if !d.approve && reason.is_none() {
        return Err(invalid("serve il motivo").into());
    }
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    current.authorize(DocumentRequestPolicy::update, ()).await?;
    type Open = (
        Uuid,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<NaiveDate>,
        Uuid,
        String,
        Option<i16>,
    );
    // SQL: `for update of r` su una join a sinistra con iscrizione, offerta e sezione
    let (person, purpose, offer, section, since, requester, kind, year): Open = crate::sql::query(
        "select r.person_id, r.purpose, coalesce(f.name_i18n ->> 'it', f.code), coalesce(s.name_i18n ->> 'it', s.code),
                ((e.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date, r.requested_by_account_id, r.kind, r.year
         from document_request r
         left join enrollment e on e.tenant_id = r.tenant_id and e.id = r.enrollment_id
         left join offer f on f.tenant_id = e.tenant_id and f.id = e.offer_id
         left join section s on s.tenant_id = f.tenant_id and s.id = f.section_id
         where r.id = $1 and r.status = 'requested' for update of r",
    )
    .bind(id).optional()
    .await?
    .ok_or(AppError::NotFound)?;
    let document = if d.approve {
        let (template, extra) = match (kind.as_str(), year) {
            ("tax_summary", Some(year)) => (
                crate::actions::fiscal::TAX_TEMPLATE,
                crate::actions::fiscal::tax_document_data(
                    person,
                    year,
                    &current.tenant.default_locale,
                )
                .await?,
            ),
            _ => (
                TEMPLATE,
                json!({
                    "enrollment": {"offer": offer, "section": section, "since": since.map(|d| d.to_string())},
                    "purpose": purpose.map(|p| format!("({p})")).unwrap_or_default(),
                }),
            ),
        };
        Some(
            crate::actions::document_templates::issue_verifiable(
                &current, template, person, extra, &origin,
            )
            .await?,
        )
    } else {
        None
    };
    update!(Request::query().filter(Request::id.eq(id)) {
        status: if d.approve {
            RequestStatus::Approved
        } else {
            RequestStatus::Rejected
        },
        rejection_reason: reason.clone(),
        issued_document_id: document,
        decided_by_account_id: current.id,
        decided_at: laravel::now().timestamp(),
    })
    .await?;
    let to: Option<(Uuid, String, String)> = db::table("account as a")
        .join(
            "person as p",
            col("p.tenant_id").eq(col("a.tenant_id")) & col("p.id").eq(col("a.person_id")),
        )
        .select(["p.id", "a.email", "p.first_name"])
        .filter(col("a.id").eq(requester))
        .first()
        .await?;
    if let Some((to, email, name)) = to {
        enqueue_email(NewEmail {
            source: None,
            person_id: Some(to),
            recipient: &email,
            template: if d.approve {
                "document-request-ready"
            } else {
                "document-request-rejected"
            },
            locale: &current.tenant.default_locale,
            payload: json!({"name": name, "reason": reason.unwrap_or_default(),
                                "tenant": current.tenant.name}),
        })
        .await?;
    }
    Ok(NoContent)
}

//! Incarichi dello staff con inquadramento, ruolo dall'elenco `staff_roles`, periodo e compenso.

use crate::http::Query;
use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde_json::Value;
use uuid::Uuid;

use laravel::model::{create, update};

use crate::actions::ledger::one_of;
use crate::actions::staff::{ENGAGEMENTS, Engagement, ensure_roles};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{Engagement as Assigned, StaffPolicy};
use crate::pagination::{FilterChoice, PageQuery};
use serde::Serialize;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EngagementQuery {
    #[param(nullable)]
    pub person_id: Option<Uuid>,
    /// `current` (in corso) o `ended` (concluso prima di oggi).
    #[param(nullable)]
    pub relation: Option<String>,
    /// Il codice del ruolo, dall'elenco `staff_roles`.
    #[param(nullable)]
    pub role: Option<String>,
    /// `read` (letta), `sent` (inviata, non ancora letta), `todo` (da emettere).
    #[param(nullable)]
    pub letter: Option<String>,
    /// `volunteer`, `sport_work`, `occasional`, `employee`, `vat`.
    #[param(nullable)]
    pub classification: Option<String>,
    #[param(nullable)]
    pub section_id: Option<Uuid>,
    /// Cerca in persona e ruolo (ogni parola).
    #[param(nullable)]
    pub q: Option<String>,
    /// `person`, `role`, `from`; `-` davanti per l'inverso. Predefinito: quelli in corso per
    /// primi, per nome.
    #[param(nullable)]
    pub sort: Option<String>,
}

/// Una pagina degli incarichi, con le unità per il filtro.
#[derive(Serialize, utoipa::ToSchema)]
pub struct EngagementPage {
    pub items: Vec<Engagement>,
    /// Incarichi in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// Le unità degli incarichi, per nome.
    pub sections: Vec<FilterChoice>,
}

/// L'ordine da `?sort=`, sempre chiuso dall'`id`; uno che non c'è è `None`.
fn ordering(sort: Option<&str>) -> Option<&'static str> {
    Some(match sort.unwrap_or_default() {
        "" => {
            "x.valid_to is not null and x.valid_to < (now() at time zone 'Europe/Rome')::date, lower(x.person_name), x.valid_from desc, x.id"
        }
        "person" => "lower(x.person_name), x.valid_from desc, x.id",
        "-person" => "lower(x.person_name) desc, x.valid_from desc, x.id",
        "role" => "lower(x.role_label), lower(x.person_name), x.id",
        "-role" => "lower(x.role_label) desc, lower(x.person_name), x.id",
        "from" => "x.valid_from, x.id",
        "-from" => "x.valid_from desc, x.id",
        _ => return None,
    })
}

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: Engagement,
    total: i64,
}

/// Gli incarichi a pagine, coi filtri e l'ordine delle colonne. Permesso `person.read`.
#[utoipa::path(get, path = "/engagements", tag = "staff", params(EngagementQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = EngagementPage),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro o un ordine che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<EngagementQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<EngagementPage>> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    one_of(q.relation.as_deref(), &["current", "ended"])?;
    one_of(q.letter.as_deref(), &["read", "sent", "todo"])?;
    let order = ordering(q.sort.as_deref()).ok_or_else(|| {
        laravel::abort_with(laravel::http::StatusCode::BAD_REQUEST, "request.invalid")
    })?;
    let text = |v: &Option<String>| v.as_deref().filter(|s| !s.is_empty()).map(str::to_owned);
    let locale = &current.tenant.default_locale;
    // SQL: `ENGAGEMENTS` con filtri facoltativi, conteggio a finestra, ordine da un elenco fisso
    let (rows, total) = page
    .fetch(
        |limit, offset| {
    crate::sql::query_built(&format!(
        "select x.*, count(*) over () as total from ({ENGAGEMENTS}) x
         where ($2::uuid is null or x.person_id = $2)
           and ($3::text is null or $3 = case when x.valid_to < (now() at time zone 'Europe/Rome')::date
                                              then 'ended' else 'current' end)
           and ($4::text is null or x.role = $4)
           and ($5::text is null or $5 = case when x.letter_acknowledged_at is not null then 'read'
                                              when x.letter_document_id is not null then 'sent' else 'todo' end)
           and ($6::text is null or x.classification = $6)
           and ($7::uuid is null or x.section_id = $7)
           and concat_ws(' ', x.person_name, x.role_label) ilike all($8::text[])
         order by {order}
         limit $9 offset $10"
    ))
    .bind(locale)
    .bind(q.person_id)
    .bind(text(&q.relation))
    .bind(text(&q.role))
    .bind(text(&q.letter))
    .bind(text(&q.classification))
    .bind(q.section_id)
    .bind(crate::actions::persons::search_words(q.q.as_deref()))
    .bind(limit)
    .bind(offset)
        },
        |r: &Counted| r.total,
    )
    .await?;
    // SQL: le unità distinte degli incarichi, col nome nella lingua dell'ente
    let sections: Vec<FilterChoice> = crate::sql::query(
        "select distinct u.id, coalesce(u.name_i18n ->> $1, u.name_i18n ->> 'it') as name
         from engagement g join section u on u.tenant_id = g.tenant_id and u.id = g.section_id
         order by name, u.id",
    )
    .bind(locale)
    .all()
    .await?;
    Ok(Json(EngagementPage {
        items: rows.into_iter().map(|r| r.row).collect(),
        total,
        page: page.page(),
        per_page: page.per_page(),
        sections,
    }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct EngagementInput {
    pub person_id: Uuid,
    pub section_id: Uuid,
    pub classification: String,
    pub role: String,
    #[schema(value_type = NaiveDate)]
    pub valid_from: laravel::time::civil::Date,
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_to: Option<laravel::time::civil::Date>,
    #[schema(value_type = Option<Object>)]
    pub rate: Option<Value>,
    pub note: Option<String>,
}

async fn check(locale: &str, e: &EngagementInput) -> Result<(), AppError> {
    if !["volunteer", "sport_work", "occasional", "employee", "vat"]
        .contains(&e.classification.as_str())
        || e.valid_to.is_some_and(|t| t < e.valid_from)
    {
        return Err(AppError::StaffInvalid("inquadramento e periodo".into()));
    }
    if let Some(rate) = &e.rate
        && !rate.is_null()
        && !(["hourly", "per_lesson", "flat"].contains(&rate["kind"].as_str().unwrap_or_default())
            && rate["amount_cents"].as_i64().is_some_and(|a| a >= 0))
    {
        return Err(AppError::StaffInvalid(
            "compenso: orario, per lezione o forfettario, con l'importo".into(),
        ));
    }
    ensure_roles(locale).await?;
    if !crate::actions::inventory::in_list("staff_roles", &e.role).await? {
        return Err(AppError::StaffInvalid("ruolo fuori dall'elenco".into()));
    }
    Ok(())
}

/// Nuovo incarico. Permesso `staff.manage`.
#[utoipa::path(post, path = "/engagements", tag = "staff", request_body = EngagementInput, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody, description = "`staff.invalid`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(e): Valid<EngagementInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(StaffPolicy::manage, ()).await?;
    check(&current.tenant.default_locale, &e).await?;
    let id = create!(Assigned {
        person_id: e.person_id,
        section_id: e.section_id,
        classification: &e.classification,
        role: &e.role,
        valid_from: e.valid_from,
        valid_to: e.valid_to,
        rate: e.rate.clone().filter(|r| !r.is_null()),
        note: e.note.as_deref().map(str::trim).filter(|n| !n.is_empty()),
    })
    .await?
    .id;
    Ok(Created(Saved { id }))
}

/// Modifica un incarico. Permesso `staff.manage`.
#[utoipa::path(put, path = "/engagements/{engagement}", tag = "staff", params(("engagement" = Uuid, Path)), request_body = EngagementInput,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(e): Valid<EngagementInput>,
) -> laravel::Result<NoContent> {
    current.authorize(StaffPolicy::manage, ()).await?;
    check(&current.tenant.default_locale, &e).await?;
    let done = update!(Assigned::query().filter(Assigned::id.eq(id)) {
        person_id: e.person_id,
        section_id: e.section_id,
        classification: &e.classification,
        role: &e.role,
        valid_from: e.valid_from,
        valid_to: e.valid_to,
        rate: e.rate.clone().filter(|r| !r.is_null()),
        note: e.note.as_deref().map(str::trim).filter(|n| !n.is_empty()),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

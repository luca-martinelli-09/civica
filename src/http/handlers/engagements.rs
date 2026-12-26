//! Incarichi dello staff con inquadramento, ruolo dall'elenco `staff_roles`, periodo e compenso.

use crate::http::Query;
use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde_json::Value;
use uuid::Uuid;

use laravel::model::{create, update};

use crate::actions::data::engagements as data;
use crate::actions::ledger::one_of;
use crate::actions::staff::{Engagement, ensure_roles};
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
    let order = data::ordering(q.sort.as_deref()).ok_or_else(|| {
        laravel::abort_with(laravel::http::StatusCode::BAD_REQUEST, "request.invalid")
    })?;
    let text = |v: &Option<String>| v.as_deref().filter(|s| !s.is_empty()).map(str::to_owned);
    let locale = &current.tenant.default_locale;
    let filters = data::EngagementFilters {
        person_id: q.person_id,
        relation: text(&q.relation),
        role: text(&q.role),
        letter: text(&q.letter),
        classification: text(&q.classification),
        section_id: q.section_id,
        q: q.q.as_deref(),
    };
    let (mut rows, total) = data::list(locale, order, &filters, &page).await?;
    if !crate::permissions::has(current.id, crate::permissions::STAFF_MANAGE).await?
        && !crate::permissions::has(current.id, crate::permissions::PAYOUT_MANAGE).await?
    {
        for r in &mut rows {
            r.rate = None;
        }
    }
    let sections = data::sections(locale).await?;
    Ok(Json(EngagementPage {
        items: rows,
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

/// Un incarico, per il modulo di modifica. Permesso `person.read`.
#[utoipa::path(get, path = "/engagements/{engagement}", tag = "staff", params(("engagement" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Engagement), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<Engagement>> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    let found = data::find(&current.tenant.default_locale, id).await?;
    Ok(Json(found.ok_or(AppError::NotFound)?))
}

/// Elimina un incarico con i suoi compensi non ancora pagati; con un compenso già in una distinta
/// no (`staff.paid`). La lettera emessa resta fra i documenti della persona. Permesso `staff.manage`.
#[utoipa::path(delete, path = "/engagements/{engagement}", tag = "staff", params(("engagement" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`staff.paid`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(StaffPolicy::manage, ()).await?;
    if data::paid_compensations(id).await? > 0 {
        return Err(AppError::StaffPaid.into());
    }
    if data::delete(id).await? == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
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

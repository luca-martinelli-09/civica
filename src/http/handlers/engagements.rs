//! Incarichi dello staff con inquadramento, ruolo dall'elenco `staff_roles`, periodo e compenso.

use crate::http::Query;
use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde_json::Value;
use uuid::Uuid;

use laravel::model::{create, update};

use crate::actions::staff::{ENGAGEMENTS, Engagement, ensure_roles};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{Engagement as Assigned, StaffPolicy};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EngagementQuery {
    #[param(nullable)]
    pub person_id: Option<Uuid>,
}

/// Gli incarichi, quelli in corso per primi. Permesso `person.read`.
#[utoipa::path(get, path = "/engagements", tag = "staff", params(EngagementQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Engagement>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<EngagementQuery>,
) -> laravel::Result<Json<Vec<Engagement>>> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    // SQL: `ENGAGEMENTS`, vedi sopra
    let rows = crate::sql::query_built(&format!(
        "{ENGAGEMENTS} where $2::uuid is null or g.person_id = $2
         order by g.valid_to is not null and g.valid_to < (now() at time zone 'Europe/Rome')::date, p.last_name, p.first_name"
    ))
    .bind(&current.tenant.default_locale)
    .bind(q.person_id)
    .all()
    .await?;
    Ok(Json(rows))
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

//! Il registro infortuni. Sono dati sanitari: serve sempre `injury.manage`.

use crate::http::{Query, Valid};
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::injuries::{CLAIM_STATUSES, InjuryFilter, InjuryRow, list};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{Injury, InjuryPolicy, Occurrence, Person};
use crate::support::time::to_naive;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct InjuryQuery {
    #[param(nullable)]
    pub person_id: Option<Uuid>,
    /// `to_report`, `reported`, `settled`, `rejected`, `not_needed`.
    #[param(nullable)]
    pub claim_status: Option<String>,
    #[param(value_type = Option<NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    #[param(value_type = Option<NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
    /// Cerca in persona, descrizione, luogo e numero della pratica.
    #[param(nullable)]
    pub q: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct InjuryInput {
    pub person_id: Uuid,
    #[schema(value_type = NaiveDate)]
    pub occurred_on: laravel::time::civil::Date,
    /// Ora locale, `18:30`.
    pub occurred_time: Option<String>,
    pub offer_id: Option<Uuid>,
    /// La lezione in cui è successo: porta con sé l'attività.
    pub occurrence_id: Option<Uuid>,
    #[validate(max_length(300))]
    pub place: Option<String>,
    #[validate(required, max_length(5000))]
    pub description: String,
    pub insurance_policy_id: Option<Uuid>,
    /// `to_report`, `reported`, `settled`, `rejected`, `not_needed`.
    pub claim_status: String,
    #[validate(max_length(100))]
    pub claim_number: Option<String>,
    #[schema(value_type = Option<NaiveDate>)]
    pub claimed_on: Option<laravel::time::civil::Date>,
    #[validate(max_length(5000))]
    pub note: Option<String>,
}

fn invalid(why: &str) -> AppError {
    AppError::InjuryInvalid(why.into())
}

fn text(v: &Option<String>) -> Option<&str> {
    v.as_deref().map(str::trim).filter(|s| !s.is_empty())
}

/// I controlli comuni; restituisce l'attività (quella della lezione, se c'è).
async fn check(i: &InjuryInput) -> Result<Option<Uuid>, AppError> {
    if !Person::query()
        .filter(Person::id.eq(i.person_id))
        .exists()
        .await?
    {
        return Err(AppError::NotFound);
    }
    let today = crate::tenancy::today().await?;
    if to_naive(i.occurred_on) > today {
        return Err(invalid("la data è nel futuro"));
    }
    if i.claimed_on.is_some_and(|d| d < i.occurred_on) {
        return Err(invalid("la denuncia è precedente all'infortunio"));
    }
    if !CLAIM_STATUSES.iter().any(|(c, _)| *c == i.claim_status) {
        return Err(invalid("stato della denuncia"));
    }
    if let Some(time) = text(&i.occurred_time)
        && (time.len() != 5 || chrono::NaiveTime::parse_from_str(time, "%H:%M").is_err())
    {
        return Err(invalid("ora"));
    }
    match i.occurrence_id {
        Some(id) => Ok(Some(
            Occurrence::find(id)
                .await?
                .ok_or_else(|| invalid("lezione"))?
                .offer_id,
        )),
        None => Ok(i.offer_id),
    }
}

/// Il registro infortuni, dal più recente. Permesso `injury.manage`.
#[utoipa::path(get, path = "/injuries", tag = "injuries", params(InjuryQuery), security(("session" = [])),
    responses((status = 200, body = Vec<InjuryRow>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<InjuryQuery>,
) -> laravel::Result<Json<Vec<InjuryRow>>> {
    current.authorize(InjuryPolicy::manage, ()).await?;
    let filter = InjuryFilter {
        id: None,
        person_id: q.person_id,
        claim_status: text(&q.claim_status),
        from: q.from.map(to_naive),
        to: q.to.map(to_naive),
        q: q.q.as_deref(),
    };
    Ok(Json(list(&current.tenant.default_locale, &filter).await?))
}

/// Un infortunio. Permesso `injury.manage`.
#[utoipa::path(get, path = "/injuries/{injury}", tag = "injuries", params(("injury" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = InjuryRow), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<InjuryRow>> {
    current.authorize(InjuryPolicy::manage, ()).await?;
    let filter = InjuryFilter {
        id: Some(id),
        ..Default::default()
    };
    let row = list(&current.tenant.default_locale, &filter)
        .await?
        .into_iter()
        .next()
        .ok_or(AppError::NotFound)?;
    Ok(Json(row))
}

/// Registra un infortunio. Permesso `injury.manage`.
#[utoipa::path(post, path = "/injuries", tag = "injuries", request_body = InjuryInput, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody, description = "`injury.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(i): Valid<InjuryInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(InjuryPolicy::manage, ()).await?;
    let offer_id = check(&i).await?;
    let id = create!(Injury {
        person_id: i.person_id,
        occurred_on: i.occurred_on,
        occurred_time: text(&i.occurred_time),
        offer_id,
        occurrence_id: i.occurrence_id,
        place: text(&i.place),
        description: i.description.trim(),
        insurance_policy_id: i.insurance_policy_id,
        claim_status: &i.claim_status,
        claim_number: text(&i.claim_number),
        claimed_on: i.claimed_on,
        note: text(&i.note),
        created_by_account_id: current.id,
    })
    .await?
    .id;
    Ok(Created(Saved { id }))
}

/// Corregge un infortunio o aggiorna la denuncia. Permesso `injury.manage`.
#[utoipa::path(put, path = "/injuries/{injury}", tag = "injuries", params(("injury" = Uuid, Path)), request_body = InjuryInput,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody, description = "`injury.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(i): Valid<InjuryInput>,
) -> laravel::Result<NoContent> {
    current.authorize(InjuryPolicy::manage, ()).await?;
    let offer_id = check(&i).await?;
    let done = update!(Injury::query().filter(Injury::id.eq(id)) {
        person_id: i.person_id,
        occurred_on: i.occurred_on,
        occurred_time: text(&i.occurred_time),
        offer_id,
        occurrence_id: i.occurrence_id,
        place: text(&i.place),
        description: i.description.trim(),
        insurance_policy_id: i.insurance_policy_id,
        claim_status: &i.claim_status,
        claim_number: text(&i.claim_number),
        claimed_on: i.claimed_on,
        note: text(&i.note),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

/// Toglie un infortunio registrato per errore, con i suoi allegati. Permesso `injury.manage`.
#[utoipa::path(delete, path = "/injuries/{injury}", tag = "injuries", params(("injury" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(InjuryPolicy::manage, ()).await?;
    crate::actions::media::clear(crate::actions::media::Collection::InjuryFiles, id).await?;
    if Injury::query().filter(Injury::id.eq(id)).delete().await? == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

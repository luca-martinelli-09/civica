//! Organi dell'ente con le cariche in corso e lo storico; la pubblicazione nella pagina trasparenza.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::governance::ensure_defaults;
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::GovernancePolicy;

pub use crate::actions::data::bodies::Body;

/// Gli organi con le cariche in corso. Permesso `person.read`.
#[utoipa::path(get, path = "/bodies", tag = "governance", security(("session" = [])),
    responses((status = 200, body = Vec<Body>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Body>>> {
    current.authorize(GovernancePolicy::view_any, ()).await?;
    let mut rows = crate::actions::data::bodies::list(&current.tenant.default_locale).await?;
    // compenso e motivo della fine: a chi gestisce le cariche, o se l'organo è già in trasparenza
    if !crate::permissions::has(current.id, crate::permissions::GOVERNANCE_MANAGE).await? {
        for office in rows
            .iter_mut()
            .filter(|b| !b.published)
            .flat_map(|b| b.offices.iter_mut().chain(&mut b.past_offices))
        {
            office.compensation_cents = None;
            office.end_reason = None;
        }
    }
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BodyInput {
    pub code: String,
    pub name: String,
    pub body_type: String,
    pub legal_entity_id: Uuid,
}

/// Crea o aggiorna un organo per codice. Permesso `governance.manage`.
#[utoipa::path(put, path = "/bodies", tag = "governance", request_body = BodyInput, security(("session" = [])),
    responses((status = 200, body = Saved), (status = 400, body = ErrorBody, description = "`governance.invalid`")))]
pub async fn update(
    current: CurrentAccount,
    Valid(b): Valid<BodyInput>,
) -> laravel::Result<Json<Saved>> {
    if b.name.trim().is_empty() {
        return Err(AppError::GovernanceInvalid("nome dell'organo".into()).into());
    }
    current.authorize(GovernancePolicy::manage, ()).await?;
    let locale = &current.tenant.default_locale;
    ensure_defaults(locale).await?;
    let id = crate::actions::data::bodies::upsert(
        &b.code,
        b.legal_entity_id,
        &b.body_type,
        b.name.trim(),
        locale,
    )
    .await?;
    Ok(Json(Saved { id }))
}

/// Elimina un organo senza cariche, nemmeno passate. Permesso `governance.manage`.
#[utoipa::path(delete, path = "/bodies/{body}", tag = "governance", params(("body" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`body.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(GovernancePolicy::manage, ()).await?;
    removals::remove("body", id, "body.in_use").await?;
    Ok(NoContent)
}

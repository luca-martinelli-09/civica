//! Tipi di organo e cariche dell'ente, creati alla prima occorrenza.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::actions::data::governance_catalog as data;
use crate::actions::data::governance_catalog::{BodyType, OfficeRole};
use crate::auth::CurrentAccount;
use crate::models::GovernancePolicy;

#[derive(Serialize, utoipa::ToSchema)]
pub struct GovernanceCatalog {
    pub body_types: Vec<BodyType>,
    pub roles: Vec<OfficeRole>,
}

/// Tipi di organo e cariche dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/governance/catalog", tag = "governance", security(("session" = [])),
    responses((status = 200, body = GovernanceCatalog)))]
pub async fn show(current: CurrentAccount) -> laravel::Result<Json<GovernanceCatalog>> {
    current.authorize(GovernancePolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    let body_types = data::body_types(locale).await?;
    let roles = data::office_roles(locale).await?;
    Ok(Json(GovernanceCatalog { body_types, roles }))
}

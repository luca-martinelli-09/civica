//! Profili della piattaforma (analisi §17.3): l'elenco con la versione applicata all'ente, e la
//! prova o l'applicazione di un profilo, che è un import della sua configurazione.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::actions::profiles::PROFILES;
use crate::auth::CurrentAccount;
use crate::models::{PersonPolicy, TenantProfile};

#[derive(Serialize, utoipa::ToSchema)]
pub struct ProfileInfo {
    pub code: String,
    pub name: String,
    pub description: String,
    pub version: i32,
    /// Versione applicata all'ente; assente = mai applicato.
    pub applied_version: Option<i32>,
}

/// Profili disponibili, con la versione già applicata all'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/profiles", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<ProfileInfo>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<ProfileInfo>>> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    let applied = TenantProfile::all().await?;
    Ok(Json(
        PROFILES
            .iter()
            .map(|p| ProfileInfo {
                code: p.code.into(),
                name: p.name.into(),
                description: p.description.into(),
                version: p.version,
                applied_version: applied
                    .iter()
                    .find(|a| a.profile_code == p.code)
                    .map(|a| a.profile_version),
            })
            .collect(),
    ))
}

//! Doppioni delle organizzazioni: stesso codice fiscale o stessa partita IVA, e la loro unione.

use std::collections::HashMap;

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use serde_json::Map;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::organizations::Organization;
use crate::models::{self, PersonMergePolicy};

#[derive(Serialize, utoipa::ToSchema)]
pub struct OrganizationDuplicatePair {
    pub a: Organization,
    pub b: Organization,
    /// `tax_code` (stesso codice fiscale) o `vat_number` (stessa partita IVA, anche scritta come
    /// codice fiscale dell'altra).
    pub reason: String,
}

/// Possibili doppioni fra le organizzazioni: stesso codice fiscale o stessa partita IVA, senza
/// spazi, maiuscole né il prefisso «IT». Permesso `person.merge`.
#[utoipa::path(get, path = "/organizations/duplicates", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<OrganizationDuplicatePair>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(
    current: CurrentAccount,
) -> laravel::Result<Json<Vec<OrganizationDuplicatePair>>> {
    current.authorize(PersonMergePolicy::create, ()).await?;
    let pairs = crate::actions::data::organization_duplicates::pairs().await?;
    let ids: Vec<Uuid> = pairs.iter().flat_map(|p| [p.a, p.b]).collect();
    // i campi personalizzati non servono per scegliere e potrebbero non essere visibili
    let found: HashMap<Uuid, models::Organization> = models::Organization::query()
        .filter(models::Organization::id.is_in(&ids))
        .get()
        .await?
        .into_iter()
        .map(|o| (o.id, o))
        .collect();
    let row = |id: &Uuid| {
        found.get(id).map(|o| Organization {
            custom: Map::new(),
            ..Organization::from(o.clone())
        })
    };
    Ok(Json(
        pairs
            .into_iter()
            .filter_map(|p| {
                Some(OrganizationDuplicatePair {
                    a: row(&p.a)?,
                    b: row(&p.b)?,
                    reason: p.reason,
                })
            })
            .collect(),
    ))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OrganizationMergeRequest {
    /// Scheda che resta.
    pub kept_id: Uuid,
    /// Scheda unita nella prima: i suoi collegamenti passano all'altra, i suoi dati riempiono i
    /// campi vuoti di quella, e va nel cestino.
    pub merged_id: Uuid,
}

/// Unisce due schede della stessa organizzazione. Permesso `person.merge`.
#[utoipa::path(post, path = "/organizations/merge", tag = "persons", request_body = OrganizationMergeRequest,
    security(("session" = [])),
    responses((status = 204, description = "Unite"),
              (status = 400, body = ErrorBody, description = "`merge.same_person`, `merge.conflict`"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente, nel cestino o già unita")))]
pub async fn store(
    current: CurrentAccount,
    Valid(req): Valid<OrganizationMergeRequest>,
) -> laravel::Result<NoContent> {
    current.authorize(PersonMergePolicy::create, ()).await?;
    crate::actions::organizations::merge(req.kept_id, req.merged_id, current.id).await?;
    Ok(NoContent)
}

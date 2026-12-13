//! Possibili doppioni nell'anagrafica.

use std::collections::HashMap;

use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::persons::PersonRow;
use crate::models::{Person, PersonMergePolicy};

#[derive(Serialize, utoipa::ToSchema)]
pub struct DuplicatePair {
    pub a: PersonRow,
    pub b: PersonRow,
    /// Perché si somigliano: `name_birth` (nome simile e stessa data di nascita) o `name` (nome
    /// simile), poi `email` e `phone` in comune, che da soli non bastano.
    pub reasons: Vec<String>,
}

/// Possibili doppioni: nome simile (anche invertito) o stessa data di nascita con nome simile;
/// email e telefono in comune solo rafforzano. Esclusi i legati da tutela o relazione e i segnati
/// come diversi. I più probabili per primi, al più 50. Permesso `person.merge`.
#[utoipa::path(get, path = "/persons/duplicates", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<DuplicatePair>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<DuplicatePair>>> {
    current.authorize(PersonMergePolicy::create, ()).await?;
    let pairs = crate::actions::data::duplicates::pairs().await?;
    let ids: Vec<Uuid> = pairs.iter().flat_map(|p| [p.a, p.b]).collect();
    let rows = Person::query()
        .filter(Person::id.is_in(&ids))
        .get()
        .await?
        .into_iter()
        .map(PersonRow::from)
        .collect();
    let people: HashMap<Uuid, PersonRow> = crate::http::handlers::persons::with_photos(rows)
        .await?
        .into_iter()
        .map(|p| (p.id, p))
        .collect();
    Ok(Json(
        pairs
            .into_iter()
            .filter_map(|p| {
                Some(DuplicatePair {
                    a: people.get(&p.a)?.clone(),
                    b: people.get(&p.b)?.clone(),
                    reasons: p.reasons,
                })
            })
            .collect(),
    ))
}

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
use crate::sql::Fetch as _;

#[derive(Serialize, utoipa::ToSchema)]
pub struct DuplicatePair {
    pub a: PersonRow,
    pub b: PersonRow,
    /// `email`, `phone`, `name_birth` (stesso nome e data di nascita), `name` (nome simile).
    pub reason: String,
}

#[derive(sqlx::FromRow)]
struct PairRow {
    a: Uuid,
    b: Uuid,
    reason: String,
}

/// Possibili doppioni: stessa email, stesso telefono, nome simile con la stessa data di nascita
/// (o senza date). Esclusi quelli segnalati come persone diverse. Permesso `person.merge`.
#[utoipa::path(get, path = "/persons/duplicates", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<DuplicatePair>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<DuplicatePair>>> {
    current.authorize(PersonMergePolicy::create, ()).await?;
    // SQL: CTE con autojoin e `similarity` (pg_trgm) sui nomi
    let pairs: Vec<PairRow> = crate::sql::query(
        "with p as (select * from person where deleted_at is null and merged_into_person_id is null)
         select distinct on (a, b) a, b, reason from (
             select x.id as a, y.id as b,
                    case when lower(x.email) = lower(y.email) then 'email'
                         when x.phone = y.phone then 'phone'
                         when x.birth_date = y.birth_date then 'name_birth'
                         else 'name' end as reason,
                    case when lower(x.email) = lower(y.email) or x.phone = y.phone then 0
                         when x.birth_date = y.birth_date then 1 else 2 end as rank
             from p x join p y on x.id < y.id
             where lower(x.email) = lower(y.email)
                or x.phone = y.phone
                or (similarity(x.first_name || ' ' || x.last_name, y.first_name || ' ' || y.last_name) > 0.6
                    and (x.birth_date = y.birth_date or x.birth_date is null or y.birth_date is null))
         ) c
         where not exists (select 1 from person_not_duplicate n where n.person_id = c.a and n.other_person_id = c.b)
         order by a, b, rank
         limit 50",
    ).all()
    .await?;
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
                    reason: p.reason,
                })
            })
            .collect(),
    ))
}

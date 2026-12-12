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
    /// Perché si somigliano: `name_birth` (nome simile e stessa data di nascita) o `name` (nome
    /// simile), poi `email` e `phone` in comune, che da soli non bastano.
    pub reasons: Vec<String>,
}

#[derive(sqlx::FromRow)]
struct PairRow {
    a: Uuid,
    b: Uuid,
    reasons: Vec<String>,
}

/// Le coppie candidate: nome simile (anche a nome e cognome invertiti) con date di nascita
/// compatibili, oppure stessa data di nascita con un nome abbastanza simile; sesso diverso
/// esclude. Lo stesso codice fiscale non serve: l'indice unico `person_tax_code` lo impedisce.
/// Email e telefono in comune (le famiglie li condividono) alzano solo il punteggio. Escluse le coppie già legate da una tutela o da
/// una relazione e quelle segnate come persone diverse.
const PAIRS_SQL: &str = "with p as (
         select id, birth_date, sex, lower(email) as email, phone,
                translate(lower(first_name || ' ' || last_name), 'àáâäãèéêëìíîïòóôöõùúûüçñ''’-', 'aaaaaeeeeiiiiooooouuuucn   ') as nm,
                translate(lower(last_name || ' ' || first_name), 'àáâäãèéêëìíîïòóôöõùúûüçñ''’-', 'aaaaaeeeeiiiiooooouuuucn   ') as mn
         from person where deleted_at is null and merged_into_person_id is null
     ), c as (
         select x.id as a, y.id as b,
                coalesce(x.birth_date = y.birth_date, false) as same_birth,
                (x.birth_date is null or y.birth_date is null or x.birth_date = y.birth_date) as birth_ok,
                (x.sex is null or y.sex is null or x.sex = y.sex) as sex_ok,
                greatest(similarity(x.nm, y.nm), similarity(x.nm, y.mn)) as sim,
                coalesce(x.email = y.email, false) as same_email,
                coalesce(x.phone = y.phone, false) as same_phone
         from p x join p y on x.id < y.id
     )
     select a, b,
            array_remove(array[
                case when same_birth and sim > 0.45 then 'name_birth'
                     when birth_ok and sim > 0.6 then 'name' end,
                case when same_email then 'email' end,
                case when same_phone then 'phone' end
            ], null) as reasons
     from c
     where sex_ok and ((same_birth and sim > 0.45) or (birth_ok and sim > 0.6))
       and not exists (select 1 from person_not_duplicate n where n.person_id = c.a and n.other_person_id = c.b)
       and not exists (select 1 from guardianship g
                       where (g.guardian_id = c.a and g.ward_id = c.b) or (g.guardian_id = c.b and g.ward_id = c.a))
       and not exists (select 1 from person_relation r
                       where (r.person_id = c.a and r.related_person_id = c.b) or (r.person_id = c.b and r.related_person_id = c.a))
     order by same_birth::int * 2 + (sim > 0.6)::int + same_email::int + same_phone::int desc,
              sim desc, a, b
     limit 50";

/// Possibili doppioni: nome simile (anche invertito) o stessa data di nascita con nome simile;
/// email e telefono in comune solo rafforzano. Esclusi i legati da tutela o relazione e i segnati
/// come diversi. I più probabili per primi, al più 50. Permesso `person.merge`.
#[utoipa::path(get, path = "/persons/duplicates", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<DuplicatePair>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<DuplicatePair>>> {
    current.authorize(PersonMergePolicy::create, ()).await?;
    // SQL: autojoin con `similarity` (pg_trgm) e i legami fra persone
    let pairs: Vec<PairRow> = crate::sql::query(PAIRS_SQL).all().await?;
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

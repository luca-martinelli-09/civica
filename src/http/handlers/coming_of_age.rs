//! Soci diventati maggiorenni in una categoria da minorenne: la proposta di cambio categoria.

use crate::http::Query;
use crate::sql::Fetch as _;
use chrono::NaiveDate;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::http::handlers::membership_ratifications::EntityFilter;
use crate::models::MembershipPolicy;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ComingOfAge {
    pub membership_id: Uuid,
    pub member_number: i32,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: NaiveDate,
    pub category: String,
    /// Categoria proposta dal tipo di tessera.
    pub proposed_category: String,
}

/// Soci maggiorenni ancora in una categoria da minorenne: la proposta di cambio categoria
/// (con il voto e la quota dal periodo successivo, secondo le regole). Permesso `person.read`.
#[utoipa::path(get, path = "/memberships/coming-of-age", tag = "members", params(EntityFilter),
    security(("session" = [])), responses((status = 200, body = Vec<ComingOfAge>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<EntityFilter>,
) -> laravel::Result<Json<Vec<ComingOfAge>>> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    // SQL: categoria dentro un array jsonb del tipo e maggiore età con un `interval`
    let rows = crate::sql::query(
        "select m.id as membership_id, m.member_number, p.first_name, p.last_name, p.birth_date, m.category,
                t.adult_category as proposed_category
         from membership m
         join person p on p.tenant_id = m.tenant_id and p.id = m.person_id
         join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
         where m.ended_on is null and ($1::uuid is null or m.legal_entity_id = $1)
           and t.adult_category is not null and t.minor_categories @> jsonb_build_array(m.category)
           and p.birth_date <= (now() at time zone 'Europe/Rome')::date - interval '18 years'
         order by p.birth_date",
    )
    .bind(q.legal_entity_id).all()
    .await?;
    Ok(Json(rows))
}

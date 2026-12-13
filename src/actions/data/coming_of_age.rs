//! Le query di `http::handlers::coming_of_age`.

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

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

/// I soci maggiorenni ancora in una categoria da minorenne (di un ente giuridico, o di tutti).
pub async fn list(legal_entity_id: Option<Uuid>) -> laravel::Result<Vec<ComingOfAge>> {
    // SQL: categoria dentro un array jsonb del tipo e maggiore età con un `interval`
    crate::sql::query(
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
    .bind(legal_entity_id)
    .all()
    .await
}

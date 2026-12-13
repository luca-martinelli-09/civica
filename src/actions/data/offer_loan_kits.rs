//! Le query di `http::handlers::offer_loan_kits`.

use serde::Serialize;
use uuid::Uuid;

use crate::models::Enrollment;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct KitPending {
    pub enrollment_id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    /// Le categorie del kit ancora da consegnare.
    pub missing: Vec<String>,
}

/// Gli iscritti in corso all'offerta a cui manca qualcosa del kit, coi nomi delle categorie
/// nella lingua data.
pub async fn pending(offer: Uuid, locale: &str) -> laravel::Result<Vec<KitPending>> {
    // SQL: le categorie del kit (operatore jsonb `?`) raccolte in un array per iscrizione
    crate::sql::query(
        "select e.id as enrollment_id, p.id as person_id, p.first_name || ' ' || p.last_name as person_name,
                array_agg(coalesce(c.name_i18n ->> $2, c.name_i18n ->> 'it') order by c.code) as missing
         from enrollment e
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         join asset_category c on c.tenant_id = o.tenant_id and o.loan_kit ? c.code
         where o.id = $1 and e.status = any($3)
           and not exists (
               select 1 from asset_loan l
               left join asset a on a.tenant_id = l.tenant_id and a.id = l.asset_id
               left join asset_stock s on s.tenant_id = l.tenant_id and s.id = l.asset_stock_id
               where l.person_id = e.person_id and l.returned_on is null
                 and coalesce(a.asset_category_id, s.asset_category_id) = c.id)
         group by e.id, p.id, p.first_name, p.last_name
         order by p.last_name, p.first_name",
    )
    .bind(offer)
    .bind(locale)
    .bind(Enrollment::ATTENDING.to_vec())
    .all()
    .await
}

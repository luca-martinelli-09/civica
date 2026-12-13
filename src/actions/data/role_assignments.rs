//! Le query di `http::handlers::role_assignments`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Se l'assegnazione è l'ultima in corso del ruolo admin sull'intero ente; blocca le assegnazioni
/// dell'admin fino alla fine della transazione, così due rimozioni insieme non lasciano l'ente senza.
pub async fn is_last_admin(id: Uuid) -> laravel::Result<bool> {
    // SQL: CTE con `for update` sulle assegnazioni dell'admin
    crate::sql::query(
        "with admins as (
             select ra.id from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
             where r.is_system and r.key = 'admin' and num_nonnulls(ra.legal_entity_id, ra.section_id, ra.offer_id) = 0
               and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)
             for update of ra)
         select $1 in (select id from admins) and (select count(*) from admins) = 1",
    )
    .bind(id).scalar_one()
    .await
}

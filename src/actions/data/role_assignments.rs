//! Le query di `http::handlers::role_assignments`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Se l'assegnazione è l'ultima in corso del ruolo admin sull'intero ente; blocca le assegnazioni
/// dell'admin fino alla fine della transazione, così due rimozioni insieme non lasciano l'ente senza.
pub async fn is_last_admin(id: Uuid) -> laravel::Result<bool> {
    // SQL: CTE con `for update` sulle assegnazioni dell'admin
    crate::sql::query(
        "with admins as (
             select ra.id, ra.valid_to from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
             where r.is_system and r.key = 'admin' and num_nonnulls(ra.legal_entity_id, ra.section_id, ra.offer_id) = 0
               and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)
             for update of ra)
         -- un incarico a termine non basta: alla scadenza l'ente resterebbe senza
         select $1 in (select id from admins)
            and not exists (select 1 from admins a where a.id <> $1
                            and (a.valid_to is null or (select x.valid_to from admins x where x.id = $1) <= a.valid_to))",
    )
    .bind(id).scalar_one()
    .await
}

/// Chiudere l'account di una persona (decesso, anonimizzazione) le toglie i ruoli: se ne ha uno
/// serve `role.manage`, e l'ultimo amministratore non si toglie.
pub async fn may_close_accounts(
    current: &crate::auth::CurrentAccount,
    person: Uuid,
) -> Result<(), crate::error::AppError> {
    // SQL: assegnazioni di oggi degli account attivi della persona
    let assignments: Vec<Uuid> = crate::sql::query(
        "select ra.id from role_assignment ra join account a on a.tenant_id = ra.tenant_id and a.id = ra.account_id
         where a.person_id = $1 and a.status <> 'disabled'
           and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)",
    )
    .bind(person)
    .scalar_all()
    .await?;
    for assignment in assignments {
        current.require(crate::permissions::ROLE_MANAGE).await?;
        if is_last_admin(assignment).await? {
            return Err(crate::error::AppError::LastAdmin);
        }
    }
    Ok(())
}

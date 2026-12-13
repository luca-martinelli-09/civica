//! Le query di `http::handlers::offices`.

use uuid::Uuid;

use crate::error::AppError;
use crate::sql::Fetch as _;

/// I ruoli che la carica concede all'account della persona, fino a fine mandato. Senza account,
/// la persona compare fra quelle da invitare negli avvisi della governance.
pub async fn grant_roles(office: Uuid) -> Result<(), AppError> {
    // SQL: `insert … select` con le chiavi dei ruoli dall'array jsonb (`jsonb_array_elements_text`)
    crate::sql::query(
        "insert into role_assignment (account_id, role_id, valid_from, valid_to, office_id, note)
         select a.id, r.id, o.starts_on, coalesce(o.ended_on, o.term_ends_on), o.id, 'Carica'
         from office o
         join option_list l on l.tenant_id = o.tenant_id and l.code = 'office_roles'
         join option_item i on i.tenant_id = l.tenant_id and i.option_list_id = l.id and i.code = o.role
         cross join lateral jsonb_array_elements_text(coalesce(i.attrs -> 'grants_roles', '[]')) g(key)
         join role r on r.tenant_id = o.tenant_id and r.key = g.key
         join account a on a.tenant_id = o.tenant_id and a.person_id = o.person_id and a.status <> 'disabled'
         where o.id = $1",
    )
    .bind(office)
    .exec()
    .await?;
    Ok(())
}

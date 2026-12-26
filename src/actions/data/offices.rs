//! Le query di `http::handlers::offices`.

use laravel::db::{self, col};
use laravel::time::civil::Date;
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

/// I ruoli che una carica dell'elenco `office_roles` concede.
pub async fn granted(office_role: &str) -> laravel::Result<Vec<Uuid>> {
    // SQL: come `grant_roles`, le chiavi dall'array jsonb
    crate::sql::query(
        "select r.id from option_list l
         join option_item i on i.tenant_id = l.tenant_id and i.option_list_id = l.id
         cross join lateral jsonb_array_elements_text(coalesce(i.attrs -> 'grants_roles', '[]')) g(key)
         join role r on r.tenant_id = l.tenant_id and r.key = g.key
         where l.code = 'office_roles' and i.code = $1",
    )
    .bind(office_role)
    .scalar_all()
    .await
}

/// Le assegnazioni in corso che la carica ha dato.
pub async fn given(office: Uuid) -> laravel::Result<Vec<Uuid>> {
    db::table("role_assignment")
        .filter(col("office_id").eq(office))
        .filter(db::raw!(
            "valid_to is null or valid_to >= (now() at time zone 'Europe/Rome')::date"
        ))
        .pluck("id")
        .await
}

/// Toglie i ruoli che la carica ha dato.
pub async fn revoke_roles(office: Uuid) -> laravel::Result<()> {
    db::table("role_assignment")
        .filter(col("office_id").eq(office))
        .delete()
        .await?;
    Ok(())
}

/// Porta i ruoli della carica sulle sue date; uno chiuso a mano prima della fine resta chiuso.
pub async fn move_roles(office: Uuid, was_until: Option<Date>) -> Result<(), AppError> {
    // SQL: update con join sulla carica e `is not distinct from`
    crate::sql::query(
        "update role_assignment ra set valid_from = o.starts_on,
                valid_to = coalesce(o.ended_on, o.term_ends_on)
         from office o
         where o.tenant_id = ra.tenant_id and o.id = ra.office_id and o.id = $1
           and ra.valid_to is not distinct from $2",
    )
    .bind(office)
    .bind(was_until.map(crate::support::time::to_naive))
    .exec()
    .await?;
    Ok(())
}

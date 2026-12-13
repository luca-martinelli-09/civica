//! Le query di `http::handlers::governance_warnings`.

use serde::Serialize;
use uuid::Uuid;

use crate::actions::governance::{OFFICES, Office};
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OfficeToInvite {
    pub office_id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub role_label: String,
}

/// Gli account attivi che amministrano tutto l'ente oggi.
pub async fn admins() -> laravel::Result<i64> {
    // SQL: account distinti con tre join e la validità ad oggi
    crate::sql::query(
        "select count(distinct a.id) from role_assignment ra
         join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id and r.is_system and r.key = 'admin'
         join account a on a.tenant_id = ra.tenant_id and a.id = ra.account_id and a.status = 'active'
         where num_nonnulls(ra.legal_entity_id, ra.section_id, ra.offer_id) = 0
           and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)",
    ).scalar_one()
    .await
}

/// Le cariche in corso col mandato che scade entro 60 giorni, coi nomi nella lingua data.
pub async fn terms_ending(locale: &str) -> laravel::Result<Vec<Office>> {
    // SQL: `OFFICES`, vedi `actions::governance`
    crate::sql::query_built(&format!(
        "{OFFICES} where o.ended_on is null and o.term_ends_on between (now() at time zone 'Europe/Rome')::date and (now() at time zone 'Europe/Rome')::date + 60 order by o.term_ends_on"
    ))
    .bind(locale).all()
    .await
}

/// Le cariche in corso che concedono ruoli a una persona ancora senza account.
pub async fn people_to_invite(locale: &str) -> laravel::Result<Vec<OfficeToInvite>> {
    // SQL: cariche in corso il cui ruolo concede ruoli (`attrs` jsonb) e la persona senza account
    crate::sql::query_built(
        "select o.id as office_id, o.person_id, p.first_name || ' ' || p.last_name as person_name,
            coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it', o.role) as role_label
         from office o
         join person p on p.tenant_id = o.tenant_id and p.id = o.person_id
         join option_list l on l.tenant_id = o.tenant_id and l.code = 'office_roles'
         join option_item i on i.tenant_id = l.tenant_id and i.option_list_id = l.id and i.code = o.role
         where o.ended_on is null and jsonb_array_length(coalesce(i.attrs -> 'grants_roles', '[]')) > 0
           and not exists (select 1 from account a where a.tenant_id = o.tenant_id and a.person_id = o.person_id and a.status <> 'disabled')
         order by o.starts_on, p.last_name",
    )
    .bind(locale).all()
    .await
}

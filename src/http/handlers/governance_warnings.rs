//! Gli avvisi della governance: amministratori, mandati in scadenza, persone da invitare.

use crate::sql::Fetch as _;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::governance::{OFFICES, Office};
use crate::auth::CurrentAccount;
use crate::models::GovernancePolicy;

#[derive(Serialize, utoipa::ToSchema)]
pub struct GovernanceWarnings {
    /// Account che amministrano tutto l'ente.
    pub admins: i64,
    /// Un solo amministratore: se se ne va, nessuno può più assegnare i ruoli.
    pub single_admin: bool,
    /// Cariche col mandato che scade entro 60 giorni.
    pub terms_ending: Vec<Office>,
    /// Cariche in corso che concedono ruoli a una persona che non ha ancora un account.
    pub people_to_invite: Vec<OfficeToInvite>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OfficeToInvite {
    pub office_id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub role_label: String,
}

/// Gli avvisi della governance. Permesso `person.read`.
#[utoipa::path(get, path = "/governance/warnings", tag = "governance", security(("session" = [])),
    responses((status = 200, body = GovernanceWarnings)))]
pub async fn show(current: CurrentAccount) -> laravel::Result<Json<GovernanceWarnings>> {
    current.authorize(GovernancePolicy::view_any, ()).await?;
    // SQL: account distinti con tre join e la validità ad oggi
    let admins: i64 = crate::sql::query(
        "select count(distinct a.id) from role_assignment ra
         join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id and r.is_system and r.key = 'admin'
         join account a on a.tenant_id = ra.tenant_id and a.id = ra.account_id and a.status = 'active'
         where num_nonnulls(ra.legal_entity_id, ra.section_id, ra.offer_id) = 0
           and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)",
    ).scalar_one()
    .await?;
    // SQL: `OFFICES`, vedi sopra
    let terms_ending = crate::sql::query_built(&format!(
        "{OFFICES} where o.ended_on is null and o.term_ends_on between (now() at time zone 'Europe/Rome')::date and (now() at time zone 'Europe/Rome')::date + 60 order by o.term_ends_on"
    ))
    .bind(&current.tenant.default_locale).all()
    .await?;
    // SQL: cariche in corso il cui ruolo concede ruoli (`attrs` jsonb) e la persona senza account
    let people_to_invite: Vec<OfficeToInvite> = crate::sql::query_built(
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
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(GovernanceWarnings {
        admins,
        single_admin: admins == 1,
        terms_ending,
        people_to_invite,
    }))
}

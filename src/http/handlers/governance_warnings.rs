//! Gli avvisi della governance: amministratori, mandati in scadenza, consegne aperte.

use crate::sql::Fetch as _;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::actions::governance::{OFFICES, Office, Task, tasks_of};
use crate::auth::CurrentAccount;
use crate::models::{self, GovernancePolicy};

#[derive(Serialize, utoipa::ToSchema)]
pub struct GovernanceWarnings {
    /// Account che amministrano tutto l'ente.
    pub admins: i64,
    /// Un solo amministratore: se se ne va, nessuno può più assegnare i ruoli.
    pub single_admin: bool,
    /// Cariche col mandato che scade entro 60 giorni.
    pub terms_ending: Vec<Office>,
    /// Voci di consegna ancora aperte.
    pub open_handovers: i64,
    /// Le cariche con voci da fare (consegne o inviti), con le loro liste.
    pub handovers: Vec<Handover>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Handover {
    pub office: Office,
    pub tasks: Vec<Task>,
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
           and current_date >= ra.valid_from and (ra.valid_to is null or current_date <= ra.valid_to)",
    ).scalar_one()
    .await?;
    // SQL: `OFFICES`, vedi sopra
    let terms_ending = crate::sql::query_built(&format!(
        "{OFFICES} where o.ended_on is null and o.term_ends_on between current_date and current_date + 60 order by o.term_ends_on"
    ))
    .bind(&current.tenant.default_locale).all()
    .await?;
    let open_handovers = models::Task::query()
        .filter(models::Task::office_id.is_not_null() & models::Task::status.eq("open"))
        .count()
        .await? as i64;
    // SQL: `OFFICES`, vedi sopra
    let offices: Vec<Office> = crate::sql::query_built(&format!(
        "{OFFICES} where exists (select 1 from task t where t.office_id = o.id and t.status = 'open')
         order by o.ended_on desc nulls first, o.starts_on desc"
    ))
    .bind(&current.tenant.default_locale).all()
    .await?;
    let mut handovers = vec![];
    for office in offices {
        let tasks = tasks_of(office.id).await?;
        handovers.push(Handover { office, tasks });
    }
    Ok(Json(GovernanceWarnings {
        admins,
        single_admin: admins == 1,
        terms_ending,
        open_handovers,
        handovers,
    }))
}

//! Le query di `http::handlers::contact_logs`.

use chrono::NaiveDate;
use laravel::db::{self, col};
use serde::{Deserialize, Serialize};
use sqlx::types::Json as Sql;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Channel {
    pub code: String,
    pub label: String,
}

/// Una parte del contatto: una persona o un'organizzazione.
#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct Party {
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    pub name: String,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ContactLog {
    pub id: Uuid,
    pub contacted_on: NaiveDate,
    pub by_person_id: Option<Uuid>,
    pub by_name: Option<String>,
    pub channel: String,
    pub channel_label: String,
    pub subject: String,
    pub outcome: Option<String>,
    pub task_id: Option<Uuid>,
    pub task_title: Option<String>,
    #[schema(value_type = Vec<Party>)]
    pub parties: Sql<Vec<Party>>,
}

/// I canali di contatto in uso, con l'etichetta nella lingua indicata.
pub async fn channels(locale: &str) -> laravel::Result<Vec<Channel>> {
    // SQL: voci di un elenco configurabile, con l'etichetta dal jsonb i18n
    crate::sql::query(
        "select i.code, coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it', i.code) as label
         from option_item i join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id
         where l.code = 'contact_channels' and i.active order by i.sort, i.code",
    )
    .bind(locale)
    .all()
    .await
}

/// I contatti di una persona, di un'organizzazione o di una cosa da fare, dal più recente.
pub async fn list(
    locale: &str,
    person_id: Option<Uuid>,
    organization_id: Option<Uuid>,
    task_id: Option<Uuid>,
) -> laravel::Result<Vec<ContactLog>> {
    // SQL: parti aggregate in json, nomi e etichette da altre tabelle, filtro su `exists`
    crate::sql::query(
        "select l.id, l.contacted_on, l.by_person_id,
                (select p.first_name || ' ' || p.last_name from person p
                 where p.tenant_id = l.tenant_id and p.id = l.by_person_id) as by_name,
                l.channel,
                coalesce((select coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it')
                          from option_item i join option_list ol on ol.tenant_id = i.tenant_id and ol.id = i.option_list_id
                          where ol.code = 'contact_channels' and i.code = l.channel), l.channel) as channel_label,
                l.subject, l.outcome, l.task_id,
                (select t.title from task t where t.tenant_id = l.tenant_id and t.id = l.task_id) as task_title,
                coalesce((select jsonb_agg(jsonb_build_object('person_id', s.person_id, 'organization_id', s.organization_id,
                              'name', coalesce(sp.first_name || ' ' || sp.last_name, so.name)) order by s.id)
                          from contact_log_party s
                          left join person sp on sp.tenant_id = s.tenant_id and sp.id = s.person_id
                          left join organization so on so.tenant_id = s.tenant_id and so.id = s.organization_id
                          where s.tenant_id = l.tenant_id and s.contact_log_id = l.id), '[]') as parties
         from contact_log l
         where ($2::uuid is null or exists (select 1 from contact_log_party s where s.contact_log_id = l.id and s.person_id = $2))
           and ($3::uuid is null or exists (select 1 from contact_log_party s where s.contact_log_id = l.id and s.organization_id = $3))
           and ($4::uuid is null or l.task_id = $4)
         order by l.contacted_on desc, l.created_at desc",
    )
    .bind(locale)
    .bind(person_id)
    .bind(organization_id)
    .bind(task_id)
    .all()
    .await
}

/// Le persone e le organizzazioni citate o assegnate nella cosa da fare.
pub async fn task_parties(task: Uuid) -> laravel::Result<(Vec<Uuid>, Vec<Uuid>)> {
    // SQL: persone e organizzazioni ammesse, citate o assegnate nella cosa da fare
    let people: Vec<Uuid> = crate::sql::query(
        "select person_id from task_contact where task_id = $1 and person_id is not null
         union select person_id from task_assignee where task_id = $1",
    )
    .bind(task)
    .scalar_all()
    .await?;
    let orgs: Vec<Uuid> = crate::sql::query(
        "select organization_id from task_contact where task_id = $1 and organization_id is not null",
    )
    .bind(task)
    .scalar_all()
    .await?;
    Ok((people, orgs))
}

/// Se il canale è una voce attiva dell'elenco dei canali.
pub async fn channel_known(channel: &str) -> laravel::Result<bool> {
    // SQL: la voce deve esistere e essere attiva nell'elenco dei canali
    crate::sql::query(
        "select exists (select 1 from option_item i join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id
                        where l.code = 'contact_channels' and i.code = $1 and i.active)",
    )
    .bind(channel)
    .scalar_one()
    .await
}

/// Toglie le parti del contatto.
pub async fn delete_parties(log: Uuid) -> laravel::Result<()> {
    db::table("contact_log_party")
        .filter(col("contact_log_id").eq(log))
        .delete()
        .await?;
    Ok(())
}

//! Le query di `http::handlers::project_tasks`.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::types::Json as Sql;
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Una persona, con il nome.
#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct Named {
    pub id: Uuid,
    pub name: String,
}

/// Un contatto citato: una persona o un'organizzazione.
#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct ContactRef {
    pub id: Uuid,
    pub name: String,
    /// `person` o `organization`.
    pub kind: String,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TaskSummary {
    pub id: Uuid,
    pub project_id: Option<Uuid>,
    pub project_name: Option<String>,
    pub title: String,
    pub status_id: Uuid,
    pub status_name: String,
    /// `open`, `waiting` o `closed`.
    pub category: String,
    pub due_on: Option<NaiveDate>,
    /// Con scadenza passata e non chiusa.
    pub overdue: bool,
    pub position: i32,
    #[schema(value_type = Vec<Named>)]
    pub assignees: Sql<Vec<Named>>,
    #[schema(value_type = Vec<ContactRef>)]
    pub contacts: Sql<Vec<ContactRef>>,
}

/// Le cose da fare che rispondono ai filtri; `all` le dà tutte, altrimenti solo quelle in cui
/// `me` è assegnato.
pub async fn summaries(
    only: Option<Uuid>,
    project_id: Option<Uuid>,
    mine: bool,
    person_id: Option<Uuid>,
    organization_id: Option<Uuid>,
    me: Uuid,
    all: bool,
) -> laravel::Result<Vec<TaskSummary>> {
    // SQL: assegnati e contatti aggregati in json, nomi da altre tabelle; con la RLS una persona
    // fuori portata resta senza nome
    crate::sql::query(
        "select t.id, t.project_id, p.name as project_name, t.title, t.status_id, s.name as status_name,
                s.category, t.due_on, coalesce(t.due_on < (now() at time zone 'Europe/Rome')::date and s.category <> 'closed', false) as overdue,
                t.position,
                coalesce((select jsonb_agg(jsonb_build_object('id', a.person_id, 'name', coalesce(pa.first_name || ' ' || pa.last_name, ''))
                                           order by pa.last_name, pa.first_name, a.person_id)
                          from task_assignee a
                          left join person pa on pa.tenant_id = a.tenant_id and pa.id = a.person_id
                          where a.tenant_id = t.tenant_id and a.task_id = t.id), '[]') as assignees,
                coalesce((select jsonb_agg(jsonb_build_object('id', coalesce(c.person_id, c.organization_id),
                                           'name', coalesce(cp.first_name || ' ' || cp.last_name, co.name, ''),
                                           'kind', case when c.person_id is not null then 'person' else 'organization' end)
                                           order by c.id)
                          from task_contact c
                          left join person cp on cp.tenant_id = c.tenant_id and cp.id = c.person_id
                          left join organization co on co.tenant_id = c.tenant_id and co.id = c.organization_id
                          where c.tenant_id = t.tenant_id and c.task_id = t.id), '[]') as contacts
         from task t
         join task_status s on s.tenant_id = t.tenant_id and s.id = t.status_id
         left join project p on p.tenant_id = t.tenant_id and p.id = t.project_id
         where ($1::uuid is null or t.id = $1)
           and ($2::uuid is null or t.project_id = $2)
           and (not $3 or (s.category <> 'closed' and exists (select 1 from task_assignee a where a.task_id = t.id and a.person_id = $6)))
           and ($4::uuid is null or exists (select 1 from task_contact c where c.task_id = t.id and c.person_id = $4)
                or exists (select 1 from task_assignee a where a.task_id = t.id and a.person_id = $4))
           and ($5::uuid is null or exists (select 1 from task_contact c where c.task_id = t.id and c.organization_id = $5))
           and ($7 or exists (select 1 from task_assignee a where a.task_id = t.id and a.person_id = $6))
         order by case when $3 then t.due_on end nulls last, case when $3 then lower(p.name) end nulls last,
                  s.position, t.position, t.created_at, t.id",
    )
    .bind(only)
    .bind(project_id)
    .bind(mine)
    .bind(person_id)
    .bind(organization_id)
    .bind(me)
    .bind(all)
    .all()
    .await
}

/// Un contatto citato come sta nelle tabelle: persona o organizzazione, con email e telefono.
#[derive(sqlx::FromRow)]
pub struct ContactRow {
    pub id: Uuid,
    pub name: String,
    pub kind: String,
    pub email: Option<String>,
    pub phone: Option<String>,
}

/// I contatti citati dalla cosa da fare, letti con la portata dell'account.
pub async fn contacts(task: Uuid) -> laravel::Result<Vec<ContactRow>> {
    // SQL: persona o organizzazione in un'unica colonna, ciò che la RLS nasconde resta vuoto
    crate::sql::query(
        "select coalesce(c.person_id, c.organization_id) as id,
                coalesce(p.first_name || ' ' || p.last_name, o.name, '') as name,
                case when c.person_id is not null then 'person' else 'organization' end as kind,
                coalesce(p.email, o.email) as email, coalesce(p.phone, o.phone) as phone
         from task_contact c
         left join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
         left join organization o on o.tenant_id = c.tenant_id and o.id = c.organization_id
         where c.task_id = $1 order by c.id",
    )
    .bind(task)
    .all()
    .await
}

/// I campi che l'elenco non porta: descrizione, creazione, chiusura, progetto archiviato.
pub async fn extra(
    task: Uuid,
) -> laravel::Result<(Option<String>, DateTime<Utc>, Option<DateTime<Utc>>, bool)> {
    // SQL: i campi che l'elenco non porta, con l'archiviazione del progetto
    crate::sql::query(
        "select t.description, t.created_at at time zone 'UTC', t.closed_at at time zone 'UTC', coalesce(p.archived_at is not null, false)
         from task t left join project p on p.tenant_id = t.tenant_id and p.id = t.project_id
         where t.id = $1",
    )
    .bind(task)
    .one()
    .await
}

/// Una nuova cosa da fare: il suo id.
pub async fn insert(
    project_id: Option<Uuid>,
    title: &str,
    description: Option<String>,
    status: Uuid,
    due_on: Option<NaiveDate>,
    account_id: Uuid,
) -> laravel::Result<Uuid> {
    // SQL: la posizione si fissa subito dopo, con `move_to`, che rinumera la colonna
    crate::sql::query(
        "insert into task (project_id, title, description, status_id, due_on, created_by_account_id)
         values ($1, $2, $3, $4, $5, $6) returning id",
    )
    .bind(project_id)
    .bind(title)
    .bind(description)
    .bind(status)
    .bind(due_on)
    .bind(account_id)
    .scalar_one()
    .await
}

/// Modifica progetto, titolo, descrizione e scadenza di una cosa da fare.
pub async fn update(
    id: Uuid,
    project_id: Option<Uuid>,
    title: &str,
    description: Option<String>,
    due_on: Option<NaiveDate>,
) -> laravel::Result<u64> {
    // SQL: il progetto cambia prima dello stato, che `move_to` confronta col progetto
    crate::sql::query(
        "update task set project_id = $2, title = $3, description = $4, due_on = $5 where id = $1",
    )
    .bind(id)
    .bind(project_id)
    .bind(title)
    .bind(description)
    .bind(due_on)
    .exec()
    .await
}

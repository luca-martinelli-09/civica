//! Cose da fare, di un progetto o della lista dell'ente. Con `project.read` ci si lavora (anche
//! senza progetto); chi è assegnato vede e modifica la propria, con i recapiti dei contatti citati,
//! anche senza `project.read` e senza `person.read`, ma non il resto del progetto. Eliminare e
//! cambiare progetto: `project.manage`.

use chrono::{DateTime, NaiveDate, Utc};
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::Authorizable as _;
use serde::{Deserialize, Serialize};
use sqlx::types::Json as Sql;
use uuid::Uuid;

use crate::actions::media::{self, Collection};
use crate::actions::tasks;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::contact_points::ContactPoint;
use crate::http::handlers::structure::{Saved, optional, required};
use crate::http::handlers::task_files::{TaskFileInfo, files_of};
use crate::http::handlers::task_statuses::{Status, statuses_of};
use crate::http::{Query, Valid};
use crate::models::{self, ProjectPolicy};
use crate::permissions::{PERSON_READ, PERSON_WRITE, PROJECT_MANAGE, PROJECT_READ};
use crate::sql::Fetch as _;
use crate::support::time::to_naive;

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

/// Un contatto citato con i suoi recapiti (vuoti se la persona è fuori dalla portata dell'account).
#[derive(Serialize, utoipa::ToSchema)]
pub struct ContactDetail {
    pub id: Uuid,
    pub name: String,
    /// `person` o `organization`.
    pub kind: String,
    /// Email e telefono principali.
    pub email: Option<String>,
    pub phone: Option<String>,
    pub contact_points: Vec<ContactPoint>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct TaskDetail {
    pub id: Uuid,
    pub project_id: Option<Uuid>,
    pub project_name: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub status_id: Uuid,
    pub status_name: String,
    pub category: String,
    pub due_on: Option<NaiveDate>,
    pub overdue: bool,
    pub position: i32,
    pub created_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    /// Il progetto è archiviato: la cosa da fare si legge soltanto.
    pub archived: bool,
    pub assignees: Vec<Named>,
    pub contacts: Vec<ContactDetail>,
    pub files: Vec<TaskFileInfo>,
    /// Gli stati tra cui scegliere (del progetto, o quelli dell'ente senza progetto), in ordine.
    pub statuses: Vec<Status>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TasksQuery {
    #[param(nullable)]
    pub project_id: Option<Uuid>,
    /// `true`: le mie cose da fare non chiuse.
    pub mine: Option<bool>,
    /// Le cose da fare che citano la persona o in cui è assegnata.
    #[param(nullable)]
    pub person_id: Option<Uuid>,
    /// Le cose da fare che citano l'organizzazione.
    #[param(nullable)]
    pub organization_id: Option<Uuid>,
}

/// Le cose da fare che rispondono ai filtri; `all` le dà tutte, altrimenti solo quelle in cui
/// `me` è assegnato.
async fn summaries(
    q: &TasksQuery,
    mine: bool,
    all: bool,
    me: Uuid,
    only: Option<Uuid>,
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
    .bind(q.project_id)
    .bind(mine)
    .bind(q.person_id)
    .bind(q.organization_id)
    .bind(me)
    .bind(all)
    .all()
    .await
}

/// L'elenco delle cose da fare. Con `mine=true` le mie non chiuse, senza permessi; con
/// `project_id` serve `project.read`; per `person_id` o `organization_id` basta `person.read`
/// (la persona deve essere nella portata dell'account) ma si vedono solo le cose da fare in cui
/// sono assegnato.
#[utoipa::path(get, path = "/tasks", tag = "projects", params(TasksQuery), security(("session" = [])),
    responses((status = 200, body = Vec<TaskSummary>), (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<TasksQuery>,
) -> laravel::Result<Json<Vec<TaskSummary>>> {
    let mine = q.mine.unwrap_or(false);
    let all = tasks::holds(&current, PROJECT_READ).await?;
    if !mine && !all {
        let by_contact = q.person_id.is_some() || q.organization_id.is_some();
        if q.project_id.is_some() || !by_contact || !tasks::holds(&current, PERSON_READ).await? {
            return Err(AppError::Forbidden(PROJECT_READ).into());
        }
        if let Some(p) = q.person_id {
            models::Person::find_or_fail(p).await?;
        }
        if let Some(o) = q.organization_id {
            models::Organization::find_or_fail(o).await?;
        }
    }
    Ok(Json(
        summaries(&q, mine, all, current.person_id, None).await?,
    ))
}

#[derive(sqlx::FromRow)]
struct ContactRow {
    id: Uuid,
    name: String,
    kind: String,
    email: Option<String>,
    phone: Option<String>,
}

/// I contatti citati; i recapiti (`details`) solo a chi ha `person.read` o è assegnato, gli altri
/// ne leggono il nome. Letti con la portata dell'account.
async fn contacts_of(task: Uuid, details: bool) -> laravel::Result<Vec<ContactDetail>> {
    // SQL: persona o organizzazione in un'unica colonna, ciò che la RLS nasconde resta vuoto
    let rows: Vec<ContactRow> = crate::sql::query(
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
    .await?;
    let mut points = if details {
        let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
        models::ContactPoint::query()
            .filter(
                models::ContactPoint::person_id.is_in(ids.clone())
                    | models::ContactPoint::organization_id.is_in(ids),
            )
            .order_by("position")
            .order_by("kind")
            .order_by("value")
            .get()
            .await?
    } else {
        vec![]
    };
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let (mine, rest): (Vec<_>, Vec<_>) = points.into_iter().partition(|p| {
            if r.kind == "person" {
                p.person_id == Some(r.id)
            } else {
                p.organization_id == Some(r.id)
            }
        });
        points = rest;
        out.push(ContactDetail {
            id: r.id,
            name: r.name,
            kind: r.kind,
            email: r.email.filter(|_| details),
            phone: r.phone.filter(|_| details),
            contact_points: mine.into_iter().map(ContactPoint::from).collect(),
        });
    }
    Ok(out)
}

async fn detail(current: &CurrentAccount, task: Uuid) -> laravel::Result<TaskDetail> {
    let q = TasksQuery {
        project_id: None,
        mine: None,
        person_id: None,
        organization_id: None,
    };
    let s = summaries(&q, false, true, current.person_id, Some(task))
        .await?
        .pop()
        .ok_or(AppError::NotFound)?;
    // SQL: i campi che l'elenco non porta, con l'archiviazione del progetto
    let (description, created_at, closed_at, archived): (
        Option<String>,
        DateTime<Utc>,
        Option<DateTime<Utc>>,
        bool,
    ) = crate::sql::query(
        "select t.description, t.created_at at time zone 'UTC', t.closed_at at time zone 'UTC', coalesce(p.archived_at is not null, false)
         from task t left join project p on p.tenant_id = t.tenant_id and p.id = t.project_id
         where t.id = $1",
    )
    .bind(task)
    .one()
    .await?;
    Ok(TaskDetail {
        id: s.id,
        project_id: s.project_id,
        project_name: s.project_name,
        title: s.title,
        description,
        status_id: s.status_id,
        status_name: s.status_name,
        category: s.category,
        due_on: s.due_on,
        overdue: s.overdue,
        position: s.position,
        created_at,
        closed_at,
        archived,
        assignees: s.assignees.0,
        contacts: contacts_of(
            task,
            tasks::holds(current, PERSON_READ).await? || tasks::is_assignee(current, task).await?,
        )
        .await?,
        files: files_of(task).await?,
        statuses: statuses_of(s.project_id).await?,
    })
}

/// Chi può lavorare sulla cosa da fare, altrimenti 403.
pub(crate) async fn ensure_work(current: &CurrentAccount, task: Uuid) -> laravel::Result<()> {
    if tasks::can_work_on(current, task).await? {
        Ok(())
    } else {
        Err(AppError::Forbidden(PROJECT_READ).into())
    }
}

/// Una cosa da fare con descrizione, contatti con i recapiti e allegati. Permesso `project.read`
/// o essere tra gli assegnati.
#[utoipa::path(get, path = "/tasks/{task}", tag = "projects", params(("task" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = TaskDetail), (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(
    current: CurrentAccount,
    task: models::Task,
) -> laravel::Result<Json<TaskDetail>> {
    if !tasks::can_see(&current, task.id).await? {
        return Err(AppError::Forbidden(PROJECT_READ).into());
    }
    Ok(Json(detail(&current, task.id).await?))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TaskInput {
    /// Il progetto; vuoto per la lista dell'ente. In modifica cambia solo con `project.manage`.
    pub project_id: Option<Uuid>,
    pub title: String,
    pub description: Option<String>,
    /// Uno stato del progetto (o dell'ente); se manca, il primo aperto (in modifica, lo stato attuale).
    pub status_id: Option<Uuid>,
    #[schema(value_type = Option<NaiveDate>)]
    pub due_on: Option<laravel::time::civil::Date>,
    pub assignees: Vec<Uuid>,
    pub persons: Vec<Uuid>,
    pub organizations: Vec<Uuid>,
}

fn unique(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort();
    ids.dedup();
    ids
}

/// Persone e organizzazioni indicate, senza doppioni. Senza `person.read` si tengono o si tolgono
/// quelle già in `task` (assegnati: si aggiunge solo se stessi); un id nuovo è 403 prima di
/// cercarlo, così non si scopre se esiste. Gli id nuovi si leggono con la portata dell'account.
async fn people(
    current: &CurrentAccount,
    task: Option<Uuid>,
    input: &TaskInput,
) -> laravel::Result<(Vec<Uuid>, Vec<Uuid>, Vec<Uuid>)> {
    let (a, p, o) = (
        unique(input.assignees.clone()),
        unique(input.persons.clone()),
        unique(input.organizations.clone()),
    );
    let (mut have_a, mut have_p, mut have_o): (Vec<Uuid>, Vec<Uuid>, Vec<Uuid>) =
        Default::default();
    if let Some(t) = task {
        // SQL: gli assegnati e i citati di adesso
        have_a = crate::sql::query("select person_id from task_assignee where task_id = $1")
            .bind(t)
            .scalar_all()
            .await?;
        have_p = crate::sql::query(
            "select person_id from task_contact where task_id = $1 and person_id is not null",
        )
        .bind(t)
        .scalar_all()
        .await?;
        have_o = crate::sql::query(
            "select organization_id from task_contact where task_id = $1 and organization_id is not null",
        )
        .bind(t)
        .scalar_all()
        .await?;
    }
    let free = tasks::holds(current, PERSON_READ).await?;
    let fresh = |ids: &[Uuid], have: &[Uuid]| -> Vec<Uuid> {
        ids.iter().filter(|i| !have.contains(i)).copied().collect()
    };
    let (new_a, new_p, new_o) = (fresh(&a, &have_a), fresh(&p, &have_p), fresh(&o, &have_o));
    if !free
        && (new_a.iter().any(|i| *i != current.person_id) || !new_p.is_empty() || !new_o.is_empty())
    {
        return Err(AppError::Forbidden(PERSON_READ).into());
    }
    for id in new_a.iter().chain(&new_p) {
        models::Person::find_or_fail(*id).await?;
    }
    for id in &new_o {
        models::Organization::find_or_fail(*id).await?;
    }
    Ok((a, p, o))
}

/// Gli assegnati e i contatti diventano quelli indicati (si tocca solo ciò che cambia).
async fn set_people(
    task: Uuid,
    assignees: Vec<Uuid>,
    persons: Vec<Uuid>,
    organizations: Vec<Uuid>,
) -> laravel::Result<()> {
    use crate::sql::query;
    // SQL: `<> all` e `unnest … on conflict do nothing` allineano le righe senza riscriverle
    query("delete from task_assignee where task_id = $1 and person_id <> all($2)")
        .bind(task)
        .bind(assignees.clone())
        .exec()
        .await?;
    query("insert into task_assignee (task_id, person_id) select $1, unnest($2::uuid[]) on conflict do nothing")
        .bind(task)
        .bind(assignees)
        .exec()
        .await?;
    query(
        "delete from task_contact where task_id = $1
         and ((person_id is not null and person_id <> all($2))
              or (organization_id is not null and organization_id <> all($3)))",
    )
    .bind(task)
    .bind(persons.clone())
    .bind(organizations.clone())
    .exec()
    .await?;
    query("insert into task_contact (task_id, person_id) select $1, unnest($2::uuid[]) on conflict do nothing")
        .bind(task)
        .bind(persons)
        .exec()
        .await?;
    query("insert into task_contact (task_id, organization_id) select $1, unnest($2::uuid[]) on conflict do nothing")
        .bind(task)
        .bind(organizations)
        .exec()
        .await?;
    Ok(())
}

/// Il progetto esiste ed è attivo.
async fn ensure_active(project: Uuid) -> laravel::Result<()> {
    if models::Project::find_or_fail(project)
        .await?
        .archived_at
        .is_some()
    {
        return Err(AppError::ProjectArchived.into());
    }
    Ok(())
}

/// Nuova cosa da fare, in fondo alla colonna. Permesso `project.read`, o `person.write` se è
/// senza progetto.
#[utoipa::path(post, path = "/tasks", tag = "projects", request_body = TaskInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`project.archived`, `task.status_invalid`, `structure.name_required`"),
              (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(input): Valid<TaskInput>,
) -> laravel::Result<Created<Saved>> {
    let allowed = tasks::holds(&current, PROJECT_READ).await?
        || (input.project_id.is_none() && tasks::holds(&current, PERSON_WRITE).await?);
    if !allowed {
        return Err(AppError::Forbidden(PROJECT_READ).into());
    }
    let title = required(&input.title)?;
    if let Some(p) = input.project_id {
        ensure_active(p).await?;
    }
    let status = match input.status_id {
        Some(s) => s,
        None => tasks::first_open_status(input.project_id).await?,
    };
    tasks::check_status(input.project_id, status).await?;
    let (assignees, persons, organizations) = people(&current, None, &input).await?;
    // SQL: la posizione si fissa subito dopo, con `move_to`, che rinumera la colonna
    let id: Uuid = crate::sql::query(
        "insert into task (project_id, title, description, status_id, due_on, created_by_account_id)
         values ($1, $2, $3, $4, $5, $6) returning id",
    )
    .bind(input.project_id)
    .bind(title)
    .bind(optional(input.description))
    .bind(status)
    .bind(input.due_on.map(to_naive))
    .bind(current.id)
    .scalar_one()
    .await?;
    tasks::move_to(id, status, i32::MAX).await?;
    set_people(id, assignees, persons, organizations).await?;
    Ok(Created(Saved { id }))
}

/// Modifica tutti i campi. Permesso `project.read` o essere tra gli assegnati; il progetto lo
/// cambia solo `project.manage`. Cambiare progetto o stato mette la cosa da fare in fondo alla colonna.
#[utoipa::path(put, path = "/tasks/{task}", tag = "projects", params(("task" = Uuid, Path)),
    request_body = TaskInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`project.archived`, `task.status_invalid`, `structure.name_required`"),
              (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    task: models::Task,
    Valid(input): Valid<TaskInput>,
) -> laravel::Result<NoContent> {
    ensure_work(&current, task.id).await?;
    tasks::ensure_writable(task.id).await?;
    let moved_project = input.project_id != task.project_id;
    if moved_project {
        if !tasks::can_manage(&current).await? {
            return Err(AppError::Forbidden(PROJECT_MANAGE).into());
        }
        if let Some(p) = input.project_id {
            ensure_active(p).await?;
        }
    }
    let title = required(&input.title)?;
    let status = match (input.status_id, moved_project) {
        (Some(s), _) => s,
        (None, true) => tasks::first_open_status(input.project_id).await?,
        (None, false) => task.status_id,
    };
    tasks::check_status(input.project_id, status).await?;
    let (assignees, persons, organizations) = people(&current, Some(task.id), &input).await?;
    // SQL: il progetto cambia prima dello stato, che `move_to` confronta col progetto
    crate::sql::query(
        "update task set project_id = $2, title = $3, description = $4, due_on = $5 where id = $1",
    )
    .bind(task.id)
    .bind(input.project_id)
    .bind(title)
    .bind(optional(input.description))
    .bind(input.due_on.map(to_naive))
    .exec()
    .await?;
    if status != task.status_id {
        tasks::move_to(task.id, status, i32::MAX).await?;
    }
    set_people(task.id, assignees, persons, organizations).await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct MoveInput {
    pub status_id: Uuid,
    /// Il posto nella colonna, da 0; oltre la fine vale in fondo.
    pub position: i32,
}

/// Mette la cosa da fare in una colonna a un posto, e rinumera la colonna. Chiudere imposta
/// `closed_at` e chi l'ha chiusa. Permesso `project.read` o essere tra gli assegnati.
#[utoipa::path(post, path = "/tasks/{task}/move", tag = "projects", params(("task" = Uuid, Path)),
    request_body = MoveInput, security(("session" = [])),
    responses((status = 204, description = "Spostata"),
              (status = 400, body = ErrorBody, description = "`task.status_invalid`"),
              (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn move_to(
    current: CurrentAccount,
    task: models::Task,
    Valid(input): Valid<MoveInput>,
) -> laravel::Result<NoContent> {
    ensure_work(&current, task.id).await?;
    tasks::ensure_writable(task.id).await?;
    tasks::move_to(task.id, input.status_id, input.position).await?;
    Ok(NoContent)
}

/// Toglie la cosa da fare, con i suoi allegati. Permesso `project.manage`.
#[utoipa::path(delete, path = "/tasks/{task}", tag = "projects", params(("task" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolta"), (status = 403, body = ErrorBody),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(current: CurrentAccount, task: models::Task) -> laravel::Result<NoContent> {
    current.authorize(ProjectPolicy::manage, ()).await?;
    tasks::ensure_writable(task.id).await?;
    // le righe di `media` se ne vanno con la cosa da fare (trigger): i file escono dal disco ora
    media::clear(Collection::TaskFiles, task.id).await?;
    task.delete().await?;
    Ok(NoContent)
}

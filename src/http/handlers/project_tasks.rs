//! Cose da fare, di un progetto o della lista dell'ente. Con `project.read` ci si lavora (anche
//! senza progetto); chi è assegnato vede e modifica la propria, con i recapiti dei contatti citati,
//! anche senza `project.read` e senza `person.read`, ma non il resto del progetto. Eliminare e
//! cambiare progetto: `project.manage`.

use chrono::{DateTime, NaiveDate, Utc};
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::project_tasks as data;
use crate::actions::data::project_tasks::{Named, TaskSummary};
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
use crate::support::time::to_naive;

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
        data::summaries(
            None,
            q.project_id,
            mine,
            q.person_id,
            q.organization_id,
            current.person_id,
            all,
        )
        .await?,
    ))
}

/// I contatti citati; i recapiti (`details`) solo a chi ha `person.read` o è assegnato, gli altri
/// ne leggono il nome. Letti con la portata dell'account.
async fn contacts_of(task: Uuid, details: bool) -> laravel::Result<Vec<ContactDetail>> {
    let rows = data::contacts(task).await?;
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
    let s = data::summaries(Some(task), None, false, None, None, current.person_id, true)
        .await?
        .pop()
        .ok_or(AppError::NotFound)?;
    let (description, created_at, closed_at, archived) = data::extra(task).await?;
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
    let (have_a, have_p, have_o) = match task {
        Some(t) => tasks::people_of(t).await?,
        None => Default::default(),
    };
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
    let id = data::insert(
        input.project_id,
        &title,
        optional(input.description),
        status,
        input.due_on.map(to_naive),
        current.id,
    )
    .await?;
    tasks::move_to(id, status, i32::MAX).await?;
    tasks::set_people(id, assignees, persons, organizations).await?;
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
    data::update(
        task.id,
        input.project_id,
        &title,
        optional(input.description),
        input.due_on.map(to_naive),
    )
    .await?;
    if status != task.status_id {
        tasks::move_to(task.id, status, i32::MAX).await?;
    }
    tasks::set_people(task.id, assignees, persons, organizations).await?;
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

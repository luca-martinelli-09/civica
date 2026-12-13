//! Stati delle cose da fare: quelli predefiniti dell'ente, la copia nei progetti e la loro modifica.

use std::collections::{BTreeMap, HashMap, HashSet};

use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::permissions::{PROJECT_MANAGE, PROJECT_READ, has};
use crate::sql::{Fetch as _, query};

/// Stati predefiniti dell'ente: nome e categoria, nell'ordine.
const DEFAULT_STATUSES: &[(&str, &str)] = &[
    ("Da fare", "open"),
    ("In corso", "open"),
    ("In attesa di risposta", "waiting"),
    ("Fatto", "closed"),
    ("Annullato", "closed"),
];

/// Uno stato della lista nuova: `id` vuoto se è da creare.
pub(crate) struct StatusDraft {
    pub id: Option<Uuid>,
    pub name: String,
    pub category: String,
}

/// Crea gli stati predefiniti se l'ente non ne ha ancora.
pub(crate) async fn ensure_default_statuses() -> Result<(), AppError> {
    let any: bool = query("select exists (select 1 from task_status where project_id is null)")
        .scalar_one()
        .await?;
    if !any {
        for (position, (name, category)) in DEFAULT_STATUSES.iter().enumerate() {
            query("insert into task_status (name, category, position) values ($1, $2, $3)")
                .bind(*name)
                .bind(*category)
                .bind(position as i32)
                .exec()
                .await?;
        }
    }
    Ok(())
}

/// Copia gli stati predefiniti dell'ente nel progetto nuovo.
pub(crate) async fn copy_default_statuses(project: Uuid) -> Result<(), AppError> {
    ensure_default_statuses().await?;
    // SQL: `insert … select` copia gli stati dell'ente in una sola istruzione
    query(
        "insert into task_status (project_id, name, category, position)
         select $1, name, category, position from task_status where project_id is null",
    )
    .bind(project)
    .exec()
    .await?;
    Ok(())
}

/// Ha il permesso (e l'ente ha il back-office, che i permessi presuppongono).
pub(crate) async fn holds(
    current: &CurrentAccount,
    permission: &'static str,
) -> Result<bool, AppError> {
    Ok(current.tenant.backoffice && has(current.id, permission).await?)
}

/// È tra gli assegnati della cosa da fare.
pub(crate) async fn is_assignee(current: &CurrentAccount, task: Uuid) -> Result<bool, AppError> {
    if !current.tenant.backoffice {
        return Ok(false);
    }
    Ok(
        query("select exists (select 1 from task_assignee where task_id = $1 and person_id = $2)")
            .bind(task)
            .bind(current.person_id)
            .scalar_one()
            .await?,
    )
}

/// Vede la cosa da fare: chi ha `project.read`, o chi è tra gli assegnati.
pub(crate) async fn can_see(current: &CurrentAccount, task: Uuid) -> Result<bool, AppError> {
    Ok(holds(current, PROJECT_READ).await? || is_assignee(current, task).await?)
}

/// In un progetto archiviato non si scrive sulle sue cose da fare (si legge soltanto).
pub(crate) async fn ensure_writable(task: Uuid) -> Result<(), AppError> {
    // SQL: `exists` con join sul progetto
    let archived: bool = query(
        "select exists (select 1 from task t join project p on p.tenant_id = t.tenant_id and p.id = t.project_id
                        where t.id = $1 and p.archived_at is not null)",
    )
    .bind(task)
    .scalar_one()
    .await?;
    if archived {
        Err(AppError::ProjectArchived)
    } else {
        Ok(())
    }
}

/// Ci lavora (modifica, sposta, allega, scrive nello storico): come `can_see`. Eliminarla e
/// cambiarle progetto restano di `project.manage`.
pub(crate) async fn can_work_on(current: &CurrentAccount, task: Uuid) -> Result<bool, AppError> {
    can_see(current, task).await
}

/// Può gestire i progetti (eliminare cose da fare, cambiarne il progetto).
pub(crate) async fn can_manage(current: &CurrentAccount) -> Result<bool, AppError> {
    holds(current, PROJECT_MANAGE).await
}

/// Lo stato deve essere del progetto (o dell'ente se la cosa da fare non ha progetto).
pub(crate) async fn check_status(project: Option<Uuid>, status: Uuid) -> Result<(), AppError> {
    // SQL: `is not distinct from` confronta anche il progetto nullo
    let ok: bool = query(
        "select exists (select 1 from task_status where id = $1 and project_id is not distinct from $2)",
    )
    .bind(status)
    .bind(project)
    .scalar_one()
    .await?;
    if ok {
        Ok(())
    } else {
        Err(AppError::TaskStatusInvalid)
    }
}

/// Il primo stato aperto del progetto, o dell'ente se `project` è vuoto.
pub(crate) async fn first_open_status(project: Option<Uuid>) -> Result<Uuid, AppError> {
    if project.is_none() {
        ensure_default_statuses().await?;
    }
    // SQL: `is not distinct from` confronta anche il progetto nullo
    query(
        "select id from task_status where project_id is not distinct from $1 and category = 'open'
         order by position limit 1",
    )
    .bind(project)
    .scalar_optional()
    .await?
    .ok_or(AppError::TaskStatusInvalid)
}

/// Sposta in `to` le cose da fare indicate da `filter` (una condizione su `task`, con `$2` per
/// l'argomento): entrare nella categoria `closed` mette `closed_at` e `closed_by_person_id`
/// (la persona dell'account che agisce), restarci li conserva (anche vuoti, dopo
/// un'anonimizzazione), uscirne li toglie.
async fn move_where(filter: &str, arg: Uuid, to: Uuid) -> Result<(), AppError> {
    // SQL: `closed_*` seguono la categoria dello stato di arrivo, in una sola istruzione; a
    // destra del `set` `closed_at` è il valore di prima: vuoto solo alla chiusura
    crate::sql::query_built(&format!(
        "update task set status_id = $1,
             closed_at = case when (select category from task_status where id = $1) = 'closed'
                              then coalesce(closed_at, now()) end,
             closed_by_person_id = case when (select category from task_status where id = $1) = 'closed'
                              then case when closed_at is null
                                   then (select person_id from account
                                         where id = nullif(current_setting('app.account_id', true), '')::uuid)
                                   else closed_by_person_id end end
         where {filter}"
    ))
    .bind(to)
    .bind(arg)
    .exec()
    .await?;
    Ok(())
}

/// Sposta una cosa da fare in un altro stato, impostando o togliendo `closed_at`.
async fn move_task(task: Uuid, to: Uuid) -> Result<(), AppError> {
    move_where("id = $2", task, to).await
}

/// Numera da 0 le cose da fare di una colonna nell'ordine dato.
async fn renumber(ids: Vec<Uuid>) -> Result<(), AppError> {
    // SQL: `unnest … with ordinality` rinumera tutte le righe in una sola istruzione
    query(
        "update task t set position = (v.pos - 1)::int
         from unnest($1::uuid[]) with ordinality as v(id, pos) where t.id = v.id",
    )
    .bind(ids)
    .exec()
    .await?;
    Ok(())
}

/// Le cose da fare della colonna in ordine, senza `except`.
async fn column(status: Uuid, except: Uuid) -> Result<Vec<Uuid>, AppError> {
    // SQL: ordine a più chiavi con esclusione, letto come elenco di id
    Ok(query(
        "select id from task where status_id = $1 and id <> $2 order by position, created_at, id",
    )
    .bind(status)
    .bind(except)
    .scalar_all()
    .await?)
}

/// Mette la cosa da fare nella colonna `status` alla `position` (oltre la fine: in fondo) e
/// rinumera da 0 la colonna di arrivo e quella di partenza; cambiare stato imposta o toglie
/// `closed_at`. Lo stato deve essere del progetto della cosa da fare.
pub(crate) async fn move_to(task: Uuid, status: Uuid, position: i32) -> Result<(), AppError> {
    let (project, from): (Option<Uuid>, Uuid) =
        query("select project_id, status_id from task where id = $1")
            .bind(task)
            .one::<(Option<Uuid>, Uuid)>()
            .await?;
    check_status(project, status).await?;
    move_task(task, status).await?;
    let mut ids = column(status, task).await?;
    ids.insert((position.max(0) as usize).min(ids.len()), task);
    renumber(ids).await?;
    if from != status {
        let rest = column(from, task).await?;
        renumber(rest).await?;
    }
    Ok(())
}

/// Sposta tutte le cose da fare di uno stato in un altro (o lo stesso, per riallinearne la
/// categoria). In un altro stato arrivano in fondo, nel loro ordine, e la colonna si rinumera.
async fn move_all(from: Uuid, to: Uuid) -> Result<(), AppError> {
    if from == to {
        return move_where("status_id = $2", from, to).await;
    }
    let mut ids = column(to, Uuid::nil()).await?;
    ids.extend(column(from, Uuid::nil()).await?);
    move_where("status_id = $2", from, to).await?;
    renumber(ids).await
}

/// Sostituisce gli stati di un progetto (o quelli dell'ente se `project` è vuoto) con la lista
/// data: l'ordine è la posizione. Gli stati tolti che hanno cose da fare vanno in `moves`.
/// Gira nella transazione della richiesta: un errore non lascia nulla a metà.
pub(crate) async fn replace_statuses(
    project: Option<Uuid>,
    statuses: Vec<StatusDraft>,
    moves: BTreeMap<Uuid, Uuid>,
) -> Result<(), AppError> {
    let mut seen = HashSet::new();
    for s in &statuses {
        if s.name.trim().is_empty() {
            return Err(AppError::NameRequired);
        }
        if !["open", "waiting", "closed"].contains(&s.category.as_str()) {
            return Err(AppError::ProjectStatusInvalid);
        }
        if !seen.insert(s.name.trim().to_lowercase()) {
            return Err(AppError::ProjectStatusDuplicate);
        }
    }
    let has = |c: &str| statuses.iter().any(|s| s.category == c);
    if !has("open") || !has("closed") {
        return Err(AppError::ProjectStatusesIncomplete);
    }

    let before: HashMap<Uuid, String> =
        query("select id, category from task_status where project_id is not distinct from $1")
            .bind(project)
            .all::<(Uuid, String)>()
            .await?
            .into_iter()
            .collect();
    let current: Vec<Uuid> = before.keys().copied().collect();
    let kept: HashSet<Uuid> = statuses.iter().filter_map(|s| s.id).collect();
    if kept.len() != statuses.iter().filter(|s| s.id.is_some()).count()
        || !kept.iter().all(|id| current.contains(id))
    {
        return Err(AppError::ProjectStatusInvalid);
    }

    // dove vanno le cose da fare degli stati tolti
    let mut targets: HashMap<Uuid, Uuid> = HashMap::new();
    for gone in current.iter().filter(|id| !kept.contains(id)) {
        let used: bool = query("select exists (select 1 from task where status_id = $1)")
            .bind(*gone)
            .scalar_one()
            .await?;
        match moves.get(gone) {
            Some(to) if kept.contains(to) => {
                targets.insert(*gone, *to);
            }
            Some(_) => return Err(AppError::ProjectStatusInvalid),
            None if used => return Err(AppError::ProjectStatusInUse),
            None => {}
        }
    }

    // i nomi di tutti gli stati (anche di quelli tolti) si liberano prima: scambi e riusi non urtano l'indice univoco
    query("update task_status set name = id::text where id = any($1)")
        .bind(current.clone())
        .exec()
        .await?;
    for (position, s) in statuses.iter().enumerate() {
        match s.id {
            Some(id) => {
                // SQL: aggiornamento a più colonne per id, nel ciclo del riordino
                query(
                    "update task_status set name = $2, category = $3, position = $4 where id = $1",
                )
                .bind(id)
                .bind(s.name.trim())
                .bind(&s.category)
                .bind(position as i32)
                .exec()
                .await?;
            }
            None => {
                query("insert into task_status (project_id, name, category, position) values ($1, $2, $3, $4)")
                    .bind(project)
                    .bind(s.name.trim())
                    .bind(&s.category)
                    .bind(position as i32)
                    .exec()
                    .await?;
            }
        }
    }
    // dove la categoria è cambiata, `closed_*` delle cose da fare dentro si riallineano
    for s in &statuses {
        if let Some(id) = s.id
            && before.get(&id) != Some(&s.category)
        {
            move_all(id, id).await?;
        }
    }
    for (gone, to) in targets {
        move_all(gone, to).await?;
    }
    for gone in current.iter().filter(|id| !kept.contains(id)) {
        query("delete from task_status where id = $1")
            .bind(*gone)
            .exec()
            .await?;
    }
    Ok(())
}

/// Gli assegnati, le persone e le organizzazioni citate della cosa da fare.
pub(crate) async fn people_of(task: Uuid) -> laravel::Result<(Vec<Uuid>, Vec<Uuid>, Vec<Uuid>)> {
    // SQL: gli assegnati e i citati di adesso
    let assignees: Vec<Uuid> =
        crate::sql::query("select person_id from task_assignee where task_id = $1")
            .bind(task)
            .scalar_all()
            .await?;
    let persons: Vec<Uuid> = crate::sql::query(
        "select person_id from task_contact where task_id = $1 and person_id is not null",
    )
    .bind(task)
    .scalar_all()
    .await?;
    let organizations: Vec<Uuid> = crate::sql::query(
        "select organization_id from task_contact where task_id = $1 and organization_id is not null",
    )
    .bind(task)
    .scalar_all()
    .await?;
    Ok((assignees, persons, organizations))
}

/// Gli assegnati e i contatti diventano quelli indicati (si tocca solo ciò che cambia).
pub(crate) async fn set_people(
    task: Uuid,
    assignees: Vec<Uuid>,
    persons: Vec<Uuid>,
    organizations: Vec<Uuid>,
) -> laravel::Result<()> {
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

//! Stati delle cose da fare: quelli predefiniti dell'ente, la copia nei progetti e la loro modifica.

use std::collections::{BTreeMap, HashMap, HashSet};

use uuid::Uuid;

use crate::error::AppError;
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
    query(
        "insert into task_status (project_id, name, category, position)
         select $1, name, category, position from task_status where project_id is null",
    )
    .bind(project)
    .exec()
    .await?;
    Ok(())
}

/// Sposta in `to` le cose da fare indicate da `filter` (una condizione su `task`, con `$2` per
/// l'argomento): chiudere nella categoria `closed` mette `closed_at`, uscirne lo toglie.
async fn move_where(filter: &str, arg: Uuid, to: Uuid) -> Result<(), AppError> {
    // SQL: `closed_at` segue la categoria dello stato di arrivo, in una sola istruzione
    crate::sql::query_built(&format!(
        "update task set status_id = $1,
             closed_at = case when (select category from task_status where id = $1) = 'closed'
                              then coalesce(closed_at, now()) end
         where {filter}"
    ))
    .bind(to)
    .bind(arg)
    .exec()
    .await?;
    Ok(())
}

/// Sposta una cosa da fare in un altro stato, impostando o togliendo `closed_at`.
#[allow(dead_code)] // lo usano le mosse delle cose da fare (Task 8)
pub(crate) async fn move_task(task: Uuid, to: Uuid) -> Result<(), AppError> {
    move_where("id = $2", task, to).await
}

/// Sposta tutte le cose da fare di uno stato in un altro.
async fn move_all(from: Uuid, to: Uuid) -> Result<(), AppError> {
    move_where("status_id = $2", from, to).await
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

    let current: Vec<Uuid> =
        query("select id from task_status where project_id is not distinct from $1")
            .bind(project)
            .scalar_all()
            .await?;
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
    // la categoria può essere cambiata: `closed_at` delle cose da fare dentro si riallinea
    for id in &kept {
        move_all(*id, *id).await?;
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

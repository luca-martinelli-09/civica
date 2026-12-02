//! Cronologia della persona: note datate degli operatori e fatti registrati (eventi di dominio),
//! dalla più recente; le note fissate restano in cima.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PERSON_READ, PERSON_WRITE};

#[derive(Clone, Copy, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum Visibility {
    /// Tutti gli operatori che vedono la persona.
    Staff,
    /// Solo chi l'ha scritta.
    Author,
    /// Solo chi ha il ruolo `role_id` (oggi), oltre all'autore.
    Role,
}

/// Una voce della cronologia: una nota o un fatto (`event_type`, es. `person.updated`).
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TimelineItem {
    pub id: Uuid,
    pub at: DateTime<Utc>,
    /// Nome di chi ha scritto la nota o compiuto l'azione.
    pub author: Option<String>,
    /// Solo per i fatti.
    pub event_type: Option<String>,
    /// Solo per le note.
    pub body: Option<String>,
    pub visibility: Option<Visibility>,
    /// Ruolo che vede la nota, per `visibility = role`.
    pub role_name: Option<String>,
    pub pinned: bool,
    /// La nota è dell'account corrente: la può modificare o togliere.
    pub mine: bool,
}

/// Cronologia di una persona. Le note "solo l'autore" degli altri non compaiono. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{id}/timeline", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<TimelineItem>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn timeline(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<TimelineItem>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let author = |account: &str| {
        format!(
            "(select p.first_name || ' ' || p.last_name from account a
              join person p on p.tenant_id = a.tenant_id and p.id = a.person_id where a.id = {account})"
        )
    };
    let items = sqlx::query_as(&format!(
        "select * from (
             select n.id, n.created_at as at, {} as author, null::text as event_type, n.body,
                    n.visibility,
                    (select coalesce(r.name_i18n ->> $3, r.name_i18n ->> 'it') from role r
                     where r.tenant_id = n.tenant_id and r.id = n.role_id) as role_name,
                    n.pinned, n.author_account_id is not distinct from $2 as mine
             from person_note n
             where n.person_id = $1
               and (n.visibility = 'staff' or n.author_account_id = $2
                    or (n.visibility = 'role' and exists (
                        select 1 from role_assignment ra where ra.account_id = $2 and ra.role_id = n.role_id
                          and current_date >= ra.valid_from and (ra.valid_to is null or current_date <= ra.valid_to))))
             union all
             select e.id, e.occurred_at, {}, e.type, null, null, null, false, false
             from domain_event e
             where (e.subject_table = 'person' and e.subject_id = $1)
                or (e.subject_table = 'guardianship'
                    and $1::text in (e.payload ->> 'guardian_id', e.payload ->> 'ward_id'))
                or (e.subject_table = 'person_relationship' and e.payload ->> 'person_id' = $1::text)
         ) t
         order by pinned desc, at desc
         limit 200",
        author("n.author_account_id"),
        author("e.account_id"),
    ))
    .bind(person)
    .bind(current.id)
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(items))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct NoteInput {
    pub body: String,
    pub visibility: Visibility,
    /// Con `visibility = role`: uno dei ruoli che l'autore ha oggi.
    pub role_id: Option<Uuid>,
    #[serde(default)]
    pub pinned: bool,
}

/// Il ruolo di una nota `role` deve essere uno di quelli dell'autore: nessuno scrive per un
/// gruppo di cui non fa parte.
async fn check_role(
    conn: &mut sqlx::PgConnection,
    account: Uuid,
    input: &NoteInput,
) -> Result<Option<Uuid>, AppError> {
    let Visibility::Role = input.visibility else {
        return Ok(None);
    };
    let role = input.role_id.ok_or(AppError::NoteRoleNotHeld)?;
    let held: bool = sqlx::query_scalar(
        "select exists (select 1 from role_assignment where account_id = $1 and role_id = $2
                        and current_date >= valid_from and (valid_to is null or current_date <= valid_to))",
    )
    .bind(account)
    .bind(role)
    .fetch_one(conn)
    .await?;
    if held {
        Ok(Some(role))
    } else {
        Err(AppError::NoteRoleNotHeld)
    }
}

fn body(input: &NoteInput) -> Result<&str, AppError> {
    let body = input.body.trim();
    if body.is_empty() {
        Err(AppError::NoteEmpty)
    } else {
        Ok(body)
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct NoteSaved {
    pub id: Uuid,
}

/// Nuova nota sulla persona. Permesso `person.write`.
#[utoipa::path(post, path = "/persons/{id}/notes", tag = "persons", params(("id" = Uuid, Path)),
    request_body = NoteInput, security(("session" = [])),
    responses((status = 201, body = NoteSaved),
              (status = 400, body = ErrorBody, description = "`note.empty`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(input): Json<NoteInput>,
) -> Result<(StatusCode, Json<NoteSaved>), AppError> {
    let text = body(&input)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let role = check_role(&mut tx, current.id, &input).await?;
    let id = sqlx::query_scalar(
        "insert into person_note (person_id, author_account_id, body, visibility, role_id, pinned)
         values ($1, $2, $3, $4, $5, $6) returning id",
    )
    .bind(person)
    .bind(current.id)
    .bind(text)
    .bind(input.visibility)
    .bind(role)
    .bind(input.pinned)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    })?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(NoteSaved { id })))
}

/// Modifica una propria nota. Permesso `person.write`.
#[utoipa::path(put, path = "/notes/{id}", tag = "persons", params(("id" = Uuid, Path)),
    request_body = NoteInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente o di un altro autore")))]
pub async fn update(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<NoteInput>,
) -> Result<StatusCode, AppError> {
    let text = body(&input)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let role = check_role(&mut tx, current.id, &input).await?;
    let updated = sqlx::query(
        "update person_note set body = $3, visibility = $4, role_id = $5, pinned = $6, updated_at = now()
         where id = $1 and author_account_id = $2",
    )
    .bind(id)
    .bind(current.id)
    .bind(text)
    .bind(input.visibility)
    .bind(role)
    .bind(input.pinned)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    if updated == 0 {
        Err(AppError::NotFound)
    } else {
        Ok(StatusCode::NO_CONTENT)
    }
}

/// Toglie una propria nota. Permesso `person.write`.
#[utoipa::path(delete, path = "/notes/{id}", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolta"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente o di un altro autore")))]
pub async fn remove(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let removed = sqlx::query("delete from person_note where id = $1 and author_account_id = $2")
        .bind(id)
        .bind(current.id)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    tx.commit().await?;
    if removed == 0 {
        Err(AppError::NotFound)
    } else {
        Ok(StatusCode::NO_CONTENT)
    }
}

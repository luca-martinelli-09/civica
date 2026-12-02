//! Cronologia della persona: note datate degli operatori e fatti registrati (eventi di dominio),
//! dalla più recente; le note fissate restano in cima.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::Valid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PersonNote, PersonNotePolicy};
use crate::permissions::PERSON_READ;

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    Serialize,
    Deserialize,
    laravel::prelude::Enum,
    sqlx::Type,
    utoipa::ToSchema,
)]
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
#[utoipa::path(get, path = "/persons/{person}/timeline", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<TimelineItem>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn timeline(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<TimelineItem>>, AppError> {
    current.require(PERSON_READ).await?;
    let author = |account: &str| {
        format!(
            "(select p.first_name || ' ' || p.last_name from account a
              join person p on p.tenant_id = a.tenant_id and p.id = a.person_id where a.id = {account})"
        )
    };
    // SQL: note e fatti in un `union all`, con nomi da sottoquery e condizioni sul jsonb
    let items = crate::sql::query_built(&format!(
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
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(items))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
async fn check_role(account: Uuid, input: &NoteInput) -> Result<Option<Uuid>, AppError> {
    let Visibility::Role = input.visibility else {
        return Ok(None);
    };
    let role = input.role_id.ok_or(AppError::NoteRoleNotHeld)?;
    let held = models::RoleAssignment::query()
        .filter(
            models::RoleAssignment::account_id.eq(account)
                & models::RoleAssignment::role_id.eq(role)
                & db::raw!(
                    "current_date >= valid_from and (valid_to is null or current_date <= valid_to)"
                ),
        )
        .exists()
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
#[utoipa::path(post, path = "/persons/{person}/notes", tag = "persons", params(("person" = Uuid, Path)),
    request_body = NoteInput, security(("session" = [])),
    responses((status = 201, body = NoteSaved),
              (status = 400, body = ErrorBody, description = "`note.empty`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn create(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Valid(input): Valid<NoteInput>,
) -> Result<(StatusCode, Json<NoteSaved>), AppError> {
    let text = body(&input)?;
    current.authorize(PersonNotePolicy::create, ()).await?;
    let role_id = check_role(current.id, &input).await?;
    let note = create!(PersonNote {
        person_id: person,
        author_account_id: current.id,
        body: text,
        visibility: input.visibility,
        role_id,
        pinned: input.pinned,
    })
    .await
    .map_err(|e| match crate::sql::is_foreign_key_violation(&e) {
        true => AppError::NotFound,
        false => e.into(),
    })?;
    Ok((StatusCode::CREATED, Json(NoteSaved { id: note.id })))
}

/// Modifica una propria nota. Permesso `person.write`.
#[utoipa::path(put, path = "/notes/{note}", tag = "persons", params(("note" = Uuid, Path)),
    request_body = NoteInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente o di un altro autore")))]
pub async fn update(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Valid(input): Valid<NoteInput>,
) -> Result<StatusCode, AppError> {
    let text = body(&input)?;
    let mut note = PersonNote::find_or_fail(id).await?;
    current.authorize(PersonNotePolicy::update, &note).await?;
    let role_id = check_role(current.id, &input).await?;
    update!(note {
        body: text,
        visibility: input.visibility,
        role_id,
        pinned: input.pinned,
        edited_at: laravel::now(),
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Toglie una propria nota. Permesso `person.write`.
#[utoipa::path(delete, path = "/notes/{note}", tag = "persons", params(("note" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolta"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente o di un altro autore")))]
pub async fn remove(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    let note = PersonNote::find_or_fail(id).await?;
    current.authorize(PersonNotePolicy::update, &note).await?;
    note.delete().await?;
    Ok(StatusCode::NO_CONTENT)
}

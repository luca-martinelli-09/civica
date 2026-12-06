//! Note degli operatori sulla persona: le vede chi indica la visibilità, le cambia solo l'autore.

use crate::http::Valid;
use laravel::db;
use laravel::http::{Created, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, Person, PersonNote, PersonNotePolicy, Visibility};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NoteInput {
    #[validate(required.message("note.empty"))]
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
                    "(now() at time zone 'Europe/Rome')::date >= valid_from and (valid_to is null or (now() at time zone 'Europe/Rome')::date <= valid_to)"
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
pub async fn store(
    current: CurrentAccount,
    person: Person,
    Valid(input): Valid<NoteInput>,
) -> laravel::Result<Created<NoteSaved>> {
    current.authorize(PersonNotePolicy::create, ()).await?;
    let role_id = check_role(current.id, &input).await?;
    let note = create!(PersonNote {
        person_id: person.id,
        author_account_id: current.id,
        body: input.body.trim(),
        visibility: input.visibility,
        role_id,
        pinned: input.pinned,
    })
    .await?;
    Ok(Created(NoteSaved { id: note.id }))
}

/// Modifica una propria nota. Permesso `person.write`.
#[utoipa::path(put, path = "/notes/{note}", tag = "persons", params(("note" = Uuid, Path)),
    request_body = NoteInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente o di un altro autore")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(input): Valid<NoteInput>,
) -> laravel::Result<NoContent> {
    let mut note = PersonNote::find_or_fail(id).await?;
    current.authorize(PersonNotePolicy::update, &note).await?;
    let role_id = check_role(current.id, &input).await?;
    update!(note {
        body: input.body.trim(),
        visibility: input.visibility,
        role_id,
        pinned: input.pinned,
        edited_at: laravel::now(),
    })
    .await?;
    Ok(NoContent)
}

/// Toglie una propria nota. Permesso `person.write`.
#[utoipa::path(delete, path = "/notes/{note}", tag = "persons", params(("note" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolta"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente o di un altro autore")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    let note = PersonNote::find_or_fail(id).await?;
    current.authorize(PersonNotePolicy::update, &note).await?;
    note.delete().await?;
    Ok(NoContent)
}

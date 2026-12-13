//! Note degli operatori su una persona o un'organizzazione: le vede chi indica la visibilità, le
//! cambia l'autore o un amministratore che le vede.

use crate::http::Valid;
use laravel::db;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

pub use crate::actions::data::notes::NoteItem;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, Party, PersonNote, PersonNotePolicy, Visibility};
use crate::permissions::PERSON_READ;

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

/// Le note di una persona o di un'organizzazione, le fissate in cima. Le note «solo l'autore»
/// degli altri non compaiono. Permesso `person.read`.
#[utoipa::path(get, path = "/parties/{party}/notes", tag = "persons", params(("party" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<NoteItem>), (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn index(
    current: CurrentAccount,
    Params(party): Params<Uuid>,
) -> laravel::Result<Json<Vec<NoteItem>>> {
    current.require(PERSON_READ).await?;
    Party::find(party).await?.ok_or(AppError::NotFound)?;
    Ok(Json(visible_notes(&current, "n.party_id", party).await?))
}

/// Le note che l'account corrente vede, dove `column` (`n.party_id`, `n.booking_id`) è `subject`.
pub(crate) async fn visible_notes(
    current: &CurrentAccount,
    column: &str,
    subject: Uuid,
) -> laravel::Result<Vec<NoteItem>> {
    let admin = crate::permissions::is_admin(current.id).await?
        && crate::permissions::has(current.id, crate::permissions::PERSON_WRITE).await?;
    let notes = crate::actions::data::notes::visible(
        column,
        subject,
        current.id,
        &current.tenant.default_locale,
        admin,
    )
    .await?;
    Ok(notes)
}

/// Nuova nota su una persona o un'organizzazione. Permesso `person.write`.
#[utoipa::path(post, path = "/parties/{party}/notes", tag = "persons", params(("party" = Uuid, Path)),
    request_body = NoteInput, security(("session" = [])),
    responses((status = 201, body = NoteSaved),
              (status = 400, body = ErrorBody, description = "`note.empty`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(party): Params<Uuid>,
    Valid(input): Valid<NoteInput>,
) -> laravel::Result<Created<NoteSaved>> {
    current.authorize(PersonNotePolicy::create, ()).await?;
    let party = Party::find(party).await?.ok_or(AppError::NotFound)?;
    let (person_id, organization_id) = if party.kind == "organization" {
        (None, Some(party.id))
    } else {
        (Some(party.id), None)
    };
    let id = write(&current, &input, person_id, organization_id, None).await?;
    Ok(Created(NoteSaved { id }))
}

/// Scrive la nota di un soggetto, di una prenotazione se c'è `booking_id`.
pub(crate) async fn write(
    current: &CurrentAccount,
    input: &NoteInput,
    person_id: Option<Uuid>,
    organization_id: Option<Uuid>,
    booking_id: Option<Uuid>,
) -> laravel::Result<Uuid> {
    let role_id = check_role(current.id, input).await?;
    let note = create!(PersonNote {
        person_id,
        organization_id,
        booking_id,
        author_account_id: current.id,
        body: input.body.trim(),
        visibility: input.visibility,
        role_id,
        pinned: input.pinned,
    })
    .await?;
    Ok(note.id)
}

/// Modifica una nota: dell'autore, o di un amministratore che la vede. Permesso `person.write`.
#[utoipa::path(put, path = "/notes/{note}", tag = "persons", params(("note" = Uuid, Path)),
    request_body = NoteInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente, o di un altro autore per chi non è amministratore")))]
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

/// Toglie una nota: dell'autore, o di un amministratore che la vede. Permesso `person.write`.
#[utoipa::path(delete, path = "/notes/{note}", tag = "persons", params(("note" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolta"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente, o di un altro autore per chi non è amministratore")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    let note = PersonNote::find_or_fail(id).await?;
    current.authorize(PersonNotePolicy::update, &note).await?;
    note.delete().await?;
    Ok(NoContent)
}

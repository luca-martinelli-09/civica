use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

use crate::auth::CurrentAccount;
use crate::permissions::PERSON_WRITE;

#[derive(
    Clone,
    Copy,
    Debug,
    PartialEq,
    serde::Serialize,
    serde::Deserialize,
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

/// Una nota degli operatori su una persona o un'organizzazione (una sola delle due).
#[model(table = "person_note")]
pub struct PersonNote {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    pub author_account_id: Option<Uuid>,
    pub body: String,
    #[default]
    pub visibility: Visibility,
    #[default]
    pub pinned: bool,
    #[default]
    pub created_at: Timestamp,
    // non `updated_at`: Laravel la riempirebbe anche alla creazione, e la nota sembrerebbe modificata
    #[column("updated_at")]
    pub edited_at: Option<Timestamp>,
    pub role_id: Option<Uuid>,
    /// La prenotazione di cui parla, se è una nota della prenotazione.
    pub booking_id: Option<Uuid>,
}

pub struct PersonNotePolicy;

#[policy]
impl PersonNotePolicy {
    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }

    /// La cambia o la toglie chi l'ha scritta, o un amministratore dell'ente se la vede; per gli
    /// altri non c'è.
    pub async fn update(account: &CurrentAccount, note: &PersonNote) -> laravel::Result<Access> {
        let mine = note.author_account_id == Some(account.id);
        if !mine
            && !(visible(account.id, note).await?
                && crate::permissions::is_admin(account.id).await?)
        {
            return Ok(Access::deny_as_not_found());
        }
        account.permits(PERSON_WRITE).await
    }
}

/// La nota si vede: per tutti, o per un ruolo che l'account ha oggi (le note «solo l'autore» no).
async fn visible(account: Uuid, note: &PersonNote) -> laravel::Result<bool> {
    match (note.visibility, note.role_id) {
        (Visibility::Staff, _) => Ok(true),
        (Visibility::Role, Some(role)) => crate::permissions::holds_role(account, role).await,
        _ => Ok(false),
    }
}

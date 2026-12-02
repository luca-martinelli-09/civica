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

/// Una nota sulla persona, nella sua cronologia.
#[model(table = "person_note")]
pub struct PersonNote {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub person_id: Uuid,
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
}

pub struct PersonNotePolicy;

#[policy]
impl PersonNotePolicy {
    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }

    /// Solo chi l'ha scritta la cambia o la toglie; per gli altri non c'è.
    pub async fn update(account: &CurrentAccount, note: &PersonNote) -> laravel::Result<Access> {
        if note.author_account_id != Some(account.id) {
            return Ok(Access::deny_as_not_found());
        }
        account.permits(PERSON_WRITE).await
    }
}

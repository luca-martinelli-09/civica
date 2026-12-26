use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, PERSON_WRITE};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum DocumentStatus {
    Uploaded,
    Verified,
    Rejected,
}

/// Documento a scadenza di una persona (certificato medico, casellario, brevetto…).
// i tipi (`document_type`) restano in SQL: `reminder_days` è un array di interi, che i modelli non hanno
#[model(table = "person_document")]
pub struct PersonDocument {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub person_id: Uuid,
    pub document_type_id: Uuid,
    pub issued_on: Option<Date>,
    pub expires_on: Option<Date>,
    pub file_key: Option<String>,
    #[default]
    pub status: DocumentStatus,
    pub rejection_reason: Option<String>,
    pub uploaded_by_account_id: Option<Uuid>,
    pub verified_by_account_id: Option<Uuid>,
    pub verified_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,
    #[default]
    pub attrs: serde_json::Value,
    pub link_url: Option<String>,
    #[default]
    pub portal_hidden: bool,
}

pub struct PersonDocumentPolicy;

#[policy]
impl PersonDocumentPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn create(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }

    pub async fn update(
        account: &CurrentAccount,
        _document: &PersonDocument,
    ) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }

    /// Verificarlo o eliminarlo: uno coi dati sanitari vuole anche `health_data.read`.
    pub async fn decide(
        account: &CurrentAccount,
        document: &PersonDocument,
    ) -> laravel::Result<Access> {
        let access = account.permits(PERSON_WRITE).await?;
        if !access.allowed() {
            return Ok(access);
        }
        let special = laravel::db::table("document_type")
            .filter(laravel::db::col("id").eq(document.document_type_id))
            .filter(laravel::db::col("privacy_class").eq("special"))
            .exists()
            .await?;
        if special {
            return account.permits(crate::permissions::HEALTH_DATA_READ).await;
        }
        Ok(access)
    }
}

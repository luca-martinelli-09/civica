use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::prelude::*;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::auth::CurrentAccount;
use crate::permissions::{PERSON_READ, PERSON_WRITE};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RequestKind {
    AttendanceCertificate,
    TaxSummary,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum RequestStatus {
    Requested,
    Approved,
    Rejected,
}

/// Richiesta di un documento dal portale: un attestato di frequenza o il riepilogo per il 730.
#[model(table = "document_request")]
pub struct DocumentRequest {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub person_id: Uuid,
    pub enrollment_id: Option<Uuid>,
    #[default]
    pub kind: RequestKind,
    pub year: Option<i16>,
    pub purpose: Option<String>,
    #[default]
    pub status: RequestStatus,
    pub rejection_reason: Option<String>,
    pub issued_document_id: Option<Uuid>,
    pub requested_by_account_id: Uuid,
    pub decided_by_account_id: Option<Uuid>,
    pub decided_at: Option<Timestamp>,
    #[default]
    pub created_at: Timestamp,
}

pub struct DocumentRequestPolicy;

#[policy]
impl DocumentRequestPolicy {
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_READ).await
    }

    pub async fn update(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(PERSON_WRITE).await
    }
}

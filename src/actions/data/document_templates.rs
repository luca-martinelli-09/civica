//! Le query di `http::handlers::document_templates`.

use chrono::{DateTime, Utc};
use laravel::db::{self, col};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::document_templates::{ISSUABLE, TemplateField};
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TemplateSummary {
    pub id: Uuid,
    pub code: String,
    /// `receipt`, `membership_card`, `ticket`, `letter`.
    pub kind: String,
    pub name: String,
    /// `a4`, `a6`, `cr80` (tessera); assente = dal template che estende.
    pub paper: Option<String>,
    /// Il template (`kind = layout`) che estende.
    pub parent_code: Option<String>,
    /// L'oggetto, per i modelli email.
    pub subject: Option<String>,
    /// A cosa serve.
    pub description: Option<String>,
    /// Versione in uso, la più recente.
    pub version: i32,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    /// Si può emettere a una persona dalla sua scheda.
    pub issuable: bool,
    /// Campi da scrivere all'emissione.
    #[schema(value_type = Vec<TemplateField>)]
    pub fields: Value,
}

/// I modelli dell'ente, ciascuno alla versione più recente.
pub async fn latest() -> laravel::Result<Vec<TemplateSummary>> {
    // SQL: `distinct on` per l'ultima versione di ogni modello
    crate::sql::query(
        "select distinct on (code) id, code, kind, name, paper, parent_code, subject, description, version, created_at, kind = any($1) as issuable, fields
         from document_template order by code, version desc",
    )
    .bind(ISSUABLE).all()
    .await
}

/// Toglie tutte le versioni di un modello; dice quante.
pub async fn delete(code: &str) -> laravel::Result<u64> {
    db::table("document_template")
        .filter(col("code").eq(code))
        .delete()
        .await
}

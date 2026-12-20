//! Le query di `http::handlers::export_templates`.

use laravel::db::{self, values};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::sql::Fetch as _;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ExportTemplateInput {
    pub name: String,
    pub dataset: String,
    pub columns: Vec<String>,
    #[schema(value_type = Object)]
    #[serde(default = "empty")]
    pub filters: Value,
    pub format: String,
    pub schedule_day: Option<i16>,
    #[serde(default)]
    pub recipients: Vec<String>,
}

fn empty() -> Value {
    json!({})
}

/// Salva un nuovo modello con colonne e destinatari già controllati: il suo id.
pub async fn insert(
    t: &ExportTemplateInput,
    columns: &[String],
    recipients: &[String],
    origin: String,
    account_id: Uuid,
) -> laravel::Result<Uuid> {
    // SQL: colonne e destinatari sono array jsonb
    crate::sql::query(
        "insert into export_template (name, dataset, columns, filters, format, schedule_day, recipients, origin, created_by_account_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9) returning id",
    )
    .bind(t.name.trim())
    .bind(&t.dataset)
    .bind(serde_json::json!(columns))
    .bind(&t.filters)
    .bind(&t.format)
    .bind(t.schedule_day)
    .bind(serde_json::json!(recipients))
    .bind(origin)
    .bind(account_id)
    .scalar_one()
    .await
}

/// Modifica un modello con colonne e destinatari già controllati: le righe cambiate.
pub async fn update(
    id: Uuid,
    t: &ExportTemplateInput,
    columns: &[String],
    recipients: &[String],
    origin: String,
    author: Uuid,
) -> laravel::Result<u64> {
    // SQL: colonne e destinatari sono array jsonb
    crate::sql::query(
        "update export_template set name = $2, dataset = $3, columns = $4, filters = $5, format = $6,
                schedule_day = $7, recipients = $8, origin = $9, created_by_account_id = $10
         where id = $1",
    )
    .bind(id)
    .bind(t.name.trim())
    .bind(&t.dataset)
    .bind(serde_json::json!(columns))
    .bind(&t.filters)
    .bind(&t.format)
    .bind(t.schedule_day)
    .bind(serde_json::json!(recipients))
    .bind(origin).bind(author)
    .exec()
    .await
}

/// Registra nel registro delle attività lo scaricamento del modello.
pub async fn audit_export(account_id: Uuid, id: Uuid) -> laravel::Result<u64> {
    db::table("audit_log")
        .insert(values! {
            account_id: account_id,
            action: "export",
            entity: "export_template",
            entity_id: id,
        })
        .await
}

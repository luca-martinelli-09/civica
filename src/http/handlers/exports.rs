//! Le esportazioni salvate e le ultime esportazioni (analisi §20.2).

use chrono::NaiveDate;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::models::ExportPolicy;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ExportTemplate {
    pub id: Uuid,
    pub name: String,
    /// Codice dell'elenco del catalogo (`lists`).
    pub dataset: String,
    /// Intestazioni delle colonne, in ordine.
    #[sqlx(json)]
    pub columns: Vec<String>,
    #[schema(value_type = Object)]
    pub filters: Value,
    /// `xlsx` o `csv`.
    pub format: String,
    /// Giorno del mese dell'invio, se programmato.
    pub schedule_day: Option<i16>,
    #[sqlx(json)]
    pub recipients: Vec<String>,
    pub last_sent_on: Option<NaiveDate>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Exports {
    pub templates: Vec<ExportTemplate>,
    pub runs: Vec<ExportRun>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ExportRun {
    pub id: Uuid,
    pub export_template_id: Uuid,
    pub template_name: String,
    /// `manual` o `schedule`.
    pub trigger: String,
    /// `queued`, `done`, `failed`.
    pub status: String,
    pub rows: Option<i32>,
    pub file_name: Option<String>,
    pub error: Option<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Esportazioni salvate e ultime esportazioni. Permesso `export.manage`.
#[utoipa::path(get, path = "/exports", tag = "exports", security(("session" = [])),
    responses((status = 200, body = Exports)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Exports>> {
    current.authorize(ExportPolicy::manage, ()).await?;
    // SQL: colonne e destinatari sono array jsonb, che il query builder non legge in un `Vec`
    let templates = crate::sql::query(
        "select id, name, dataset, columns, filters, format, schedule_day, recipients, last_sent_on
         from export_template order by lower(name)",
    )
    .all()
    .await?;
    // SQL: il nome del modello da un'altra tabella, date del contratto
    let runs = crate::sql::query(
        "select r.id, r.export_template_id, t.name as template_name, r.trigger, r.status, r.rows, r.file_name,
                r.error, r.created_at
         from export_run r join export_template t on t.tenant_id = r.tenant_id and t.id = r.export_template_id
         order by r.created_at desc limit 30",
    ).all()
    .await?;
    Ok(Json(Exports { templates, runs }))
}

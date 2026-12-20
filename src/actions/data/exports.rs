//! Le query di `http::handlers::exports`.

use chrono::NaiveDate;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::pagination::PageQuery;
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

#[derive(sqlx::FromRow)]
struct CountedRun {
    #[sqlx(flatten)]
    run: ExportRun,
    total: i64,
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

/// Le esportazioni salvate, per nome.
pub async fn templates() -> laravel::Result<Vec<ExportTemplate>> {
    // SQL: colonne e destinatari sono array jsonb, che il query builder non legge in un `Vec`
    crate::sql::query(
        "select id, name, dataset, columns, filters, format, schedule_day, recipients, last_sent_on
         from export_template order by lower(name)",
    )
    .all()
    .await
}

/// Una pagina dello storico delle esportazioni, dalle più recenti, col numero di tutte.
pub async fn runs(page: &PageQuery, account: Uuid) -> laravel::Result<(Vec<ExportRun>, i64)> {
    // SQL: il nome del modello da un'altra tabella, date del contratto, conteggio a finestra
    let (runs, total) = page
    .fetch(
        |limit, offset| {
    crate::sql::query(
        "select r.id, r.export_template_id, t.name as template_name, r.trigger, r.status, r.rows, r.file_name,
                r.error, r.created_at, count(*) over () as total
         from export_run r join export_template t on t.tenant_id = r.tenant_id and t.id = r.export_template_id
         where r.created_by_account_id = $3 and r.authorization_hash is not null
         order by r.created_at desc, r.id limit $1 offset $2",
    )
    .bind(limit)
    .bind(offset).bind(account)
        },
        |r: &CountedRun| r.total,
    )
    .await?;
    Ok((runs.into_iter().map(|r| r.run).collect(), total))
}

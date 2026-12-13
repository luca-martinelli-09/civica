//! Le query di `http::handlers::imports`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::imports::{GuidedImportReport, UNDO_DAYS};
use crate::pagination::PageQuery;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ImportRunSummary {
    pub id: Uuid,
    pub kind: String,
    pub file_name: String,
    /// `ready`, `done`, `undone`.
    pub status: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub imported_at: Option<DateTime<Utc>>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub undone_at: Option<DateTime<Utc>>,
    /// Fino a quando si annulla.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub undo_until: Option<DateTime<Utc>>,
    #[schema(value_type = Option<GuidedImportReport>)]
    pub report: Option<Value>,
}

#[derive(sqlx::FromRow)]
struct CountedRun {
    #[sqlx(flatten)]
    run: ImportRunSummary,
    total: i64,
}

/// Una pagina degli import dell'ente, dai più recenti, e il loro numero totale.
pub async fn page(page: &PageQuery) -> laravel::Result<(Vec<ImportRunSummary>, i64)> {
    // SQL: la scadenza dell'annullo con `make_interval`, date del contratto, conteggio a finestra
    let (rows, total) = page
        .fetch(
            |limit, offset| {
                crate::sql::query(
                    "select id, kind, file_name, status, created_at, imported_at, undone_at,
                            case when status = 'done' then imported_at + make_interval(days => $1) end as undo_until, report,
                            count(*) over () as total
                     from import_run where status <> 'ready' or report is not null
                     order by created_at desc, id limit $2 offset $3",
                )
                .bind(UNDO_DAYS as i32)
                .bind(limit)
                .bind(offset)
            },
            |r: &CountedRun| r.total,
        )
        .await?;
    Ok((rows.into_iter().map(|r| r.run).collect(), total))
}

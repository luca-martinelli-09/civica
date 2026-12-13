//! Le query di `http::handlers::tags`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Crea il tag, o riprende quello attivo con lo stesso nome: il suo id.
pub async fn upsert(
    name: &str,
    color: Option<String>,
    report_line: Option<String>,
) -> laravel::Result<Uuid> {
    // SQL: upsert sull'indice parziale `lower(name) where archived_at is null`, con l'id
    crate::sql::query(
        "insert into tag (name, color, report_line) values ($1, $2, $3)
         on conflict (tenant_id, lower(name)) where archived_at is null do update set name = excluded.name
         returning id",
    )
    .bind(name)
    .bind(color)
    .bind(report_line)
    .scalar_one()
    .await
}

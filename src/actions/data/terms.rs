//! Le query di `http::handlers::terms`.

use uuid::Uuid;

use crate::error::AppError;
use crate::sql::Fetch as _;

/// Imposta l'etichetta di un termine in una lingua, conservando le altre lingue.
pub async fn upsert_label(
    section_id: Option<Uuid>,
    term: &str,
    locale: &str,
    singular: &str,
    plural: &str,
) -> laravel::Result<()> {
    // SQL: upsert che fonde le lingue nel jsonb (`labels || excluded.labels`)
    crate::sql::query(
        "insert into term_label (section_id, term, labels) values ($1, $2, jsonb_build_object($3::text, jsonb_build_array($4::text, $5::text)))
         on conflict (tenant_id, section_id, term)
         do update set labels = term_label.labels || excluded.labels",
    )
    .bind(section_id)
    .bind(term)
    .bind(locale)
    .bind(singular)
    .bind(plural).exec()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    })?;
    Ok(())
}

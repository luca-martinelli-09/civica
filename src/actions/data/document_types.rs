//! Le query di `http::handlers::document_types`.

use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

const NAME: &str = "coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))";

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct DocumentType {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub has_expiry: bool,
    /// `common` o `special` (dato sanitario: scadenza visibile, contenuto riservato).
    pub privacy_class: String,
    pub needs_verification: bool,
    #[sqlx(json)]
    pub reminder_days: Vec<i32>,
    pub active: bool,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct DocumentTypeInput {
    pub code: String,
    #[validate(required.message("structure.name_required"))]
    pub name: String,
    pub has_expiry: bool,
    /// `common` o `special`.
    pub privacy_class: String,
    #[serde(default)]
    pub needs_verification: bool,
    /// Giorni degli avvisi, fra -365 e 365: prima della scadenza, o dopo se negativi.
    pub reminder_days: Vec<i32>,
    pub active: bool,
}

/// I tipi di documento dell'ente, col nome nella lingua indicata.
pub async fn list(locale: &str) -> laravel::Result<Vec<DocumentType>> {
    // SQL: il query builder non legge il jsonb in un `Vec`
    crate::sql::query_built(&format!(
        "select id, code, {NAME} as name, has_expiry, privacy_class, needs_verification, reminder_days, active
         from document_type order by not active, 3"
    ))
    .bind(locale)
    .all()
    .await
}

/// Aggiunge un tipo di documento; restituisce il suo id.
pub async fn insert(
    t: &DocumentTypeInput,
    code: String,
    locale: &str,
    name: String,
) -> laravel::Result<Uuid> {
    // SQL: i modelli non scrivono il jsonb di `reminder_days`
    crate::sql::query(
        "insert into document_type (code, name_i18n, has_expiry, privacy_class, needs_verification, reminder_days, active)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5, $6, $7, $8) returning id",
    )
    .bind(code)
    .bind(locale)
    .bind(name)
    .bind(t.has_expiry)
    .bind(&t.privacy_class)
    .bind(t.needs_verification)
    .bind(serde_json::json!(t.reminder_days))
    .bind(t.active)
    .scalar_one()
    .await
}

/// Modifica un tipo di documento; dice quante righe ha toccato.
pub async fn update(
    id: Uuid,
    t: &DocumentTypeInput,
    code: String,
    locale: &str,
    name: String,
) -> laravel::Result<u64> {
    // SQL: il nome si fonde nel jsonb
    crate::sql::query(
        "update document_type set code = $2, name_i18n = name_i18n || jsonb_build_object($3::text, $4::text),
                has_expiry = $5, privacy_class = $6, needs_verification = $7, reminder_days = $8, active = $9
         where id = $1",
    )
    .bind(id)
    .bind(code)
    .bind(locale)
    .bind(name)
    .bind(t.has_expiry)
    .bind(&t.privacy_class)
    .bind(t.needs_verification)
    .bind(serde_json::json!(t.reminder_days))
    .bind(t.active)
    .exec()
    .await
}

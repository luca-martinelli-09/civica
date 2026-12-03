//! Tipi di documento a scadenza dell'ente: se scade, con quanti giorni di anticipo avvisare, se è
//! un dato sanitario.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::documents::DocumentSaved;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};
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
    pub reminder_days: Vec<i32>,
    pub active: bool,
}

/// Tipi di documento dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/document-types", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<DocumentType>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<DocumentType>>> {
    current.require(PERSON_READ).await?;
    // SQL: `reminder_days` è un array di interi, che il query builder non legge
    let rows = crate::sql::query_built(&format!(
        "select id, code, {NAME} as name, has_expiry, privacy_class, needs_verification, reminder_days, active
         from document_type order by not active, 3"
    ))
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(rows))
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
    /// Giorni di anticipo degli avvisi, fra 0 e 365.
    pub reminder_days: Vec<i32>,
    pub active: bool,
}

fn check_type(t: &DocumentTypeInput) -> Result<(String, String), AppError> {
    let code = t.code.trim().to_lowercase();
    let ok = code
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok {
        return Err(AppError::CodeInvalid);
    }
    let name = t.name.trim();
    if !matches!(t.privacy_class.as_str(), "common" | "special")
        || t.reminder_days.iter().any(|d| !(0..=365).contains(d))
    {
        return Err(AppError::DocumentTypeInvalid);
    }
    Ok((code, name.to_owned()))
}

/// Nuovo tipo di documento. Permesso `structure.manage`.
#[utoipa::path(post, path = "/document-types", tag = "persons", request_body = DocumentTypeInput,
    security(("session" = [])),
    responses((status = 201, body = DocumentSaved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`, `document.type_invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(t): Valid<DocumentTypeInput>,
) -> laravel::Result<Created<DocumentSaved>> {
    let (code, name) = check_type(&t)?;
    current.require(STRUCTURE_MANAGE).await?;
    // SQL: `reminder_days` è un array di interi, che i modelli non scrivono
    let id = crate::sql::query(
        "insert into document_type (code, name_i18n, has_expiry, privacy_class, needs_verification, reminder_days, active)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5, $6, $7, $8) returning id",
    )
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(name)
    .bind(t.has_expiry)
    .bind(&t.privacy_class)
    .bind(t.needs_verification)
    .bind(&t.reminder_days)
    .bind(t.active).scalar_one()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        _ => e.into(),
    })?;
    Ok(Created(DocumentSaved { id }))
}

/// Modifica un tipo di documento. Permesso `structure.manage`.
#[utoipa::path(put, path = "/document-types/{document_type}", tag = "persons", params(("document_type" = Uuid, Path)),
    request_body = DocumentTypeInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(t): Valid<DocumentTypeInput>,
) -> laravel::Result<NoContent> {
    let (code, name) = check_type(&t)?;
    current.require(STRUCTURE_MANAGE).await?;
    // SQL: `reminder_days` è un array di interi; il nome si fonde nel jsonb
    let updated = crate::sql::query(
        "update document_type set code = $2, name_i18n = name_i18n || jsonb_build_object($3::text, $4::text),
                has_expiry = $5, privacy_class = $6, needs_verification = $7, reminder_days = $8, active = $9
         where id = $1",
    )
    .bind(id)
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(name)
    .bind(t.has_expiry)
    .bind(&t.privacy_class)
    .bind(t.needs_verification)
    .bind(&t.reminder_days)
    .bind(t.active).exec()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        _ => e.into(),
    })?
    ;
    if updated == 0 {
        Err(AppError::NotFound.into())
    } else {
        Ok(NoContent)
    }
}

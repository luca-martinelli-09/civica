//! Tipi di documento a scadenza dell'ente: se scade, con quanti giorni di anticipo avvisare, se è
//! un dato sanitario.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::data::document_types::{DocumentType, DocumentTypeInput};
use crate::actions::documents::DocumentSaved;
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};

/// Tipi di documento dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/document-types", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<DocumentType>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<DocumentType>>> {
    current.require(PERSON_READ).await?;
    let rows = crate::actions::data::document_types::list(&current.tenant.default_locale).await?;
    Ok(Json(rows))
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
        || t.reminder_days.len() > 50
        || t.reminder_days.iter().any(|d| !(-365..=365).contains(d))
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
    let locale = &current.tenant.default_locale;
    let id = crate::actions::data::document_types::insert(&t, code, locale, name)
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
    // da particolare a comune i certificati già caricati li leggerebbero tutti
    let was: Option<String> = laravel::db::table("document_type")
        .filter(laravel::db::col("id").eq(id))
        .value("privacy_class")
        .await?;
    if was.as_deref() == Some("special") && t.privacy_class != "special" {
        current
            .require(crate::permissions::HEALTH_DATA_READ)
            .await?;
    }
    let locale = &current.tenant.default_locale;
    let updated = crate::actions::data::document_types::update(id, &t, code, locale, name)
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) if db.is_unique_violation() => AppError::CodeTaken,
            _ => e.into(),
        })?;
    if updated == 0 {
        Err(AppError::NotFound.into())
    } else {
        Ok(NoContent)
    }
}

/// Elimina un tipo senza documenti, che nessuna regola chiede. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/document-types/{document_type}", tag = "persons", params(("document_type" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`document_type.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(STRUCTURE_MANAGE).await?;
    let code = removals::code_of("document_type", id).await?;
    let named = removals::named_in_conditions("document_type", Some(&code)).await?;
    removals::refuse_if(named, "document_type.in_use")?;
    removals::remove("document_type", id, "document_type.in_use").await?;
    Ok(NoContent)
}

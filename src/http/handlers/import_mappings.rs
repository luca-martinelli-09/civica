//! Gli abbinamenti salvati delle colonne di un file d'import ai campi, per tipo d'import.

use std::collections::HashMap;

use crate::http::Query;
use crate::http::Valid;
use laravel::db::{self, col, values};
use laravel::http::{Json, NoContent};
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::imports::ImportKind;
use crate::models::ImportPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct ImportMapping {
    /// `members`, `installments`, `loans`.
    pub kind: String,
    pub name: String,
    #[schema(value_type = HashMap<String, String>)]
    #[db(json)]
    pub mapping: HashMap<String, String>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MappingQuery {
    pub kind: ImportKind,
}

/// Abbinamenti salvati per il tipo d'import. Permesso `data.import`.
#[utoipa::path(get, path = "/import-mappings", tag = "imports", params(MappingQuery), security(("session" = [])),
    responses((status = 200, body = Vec<ImportMapping>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<MappingQuery>,
) -> laravel::Result<Json<Vec<ImportMapping>>> {
    current.authorize(ImportPolicy::import, ()).await?;
    let rows = db::table("import_mapping")
        .select(["kind", "name", "mapping"])
        .filter(col("kind").eq(q.kind.code()))
        .order_by("name")
        .get()
        .await?;
    Ok(Json(rows))
}

/// Salva (o sostituisce, con lo stesso nome) un abbinamento. Permesso `data.import`.
#[utoipa::path(put, path = "/import-mappings", tag = "imports", request_body = ImportMapping,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Valid(m): Valid<ImportMapping>,
) -> laravel::Result<NoContent> {
    let kind = ImportKind::parse(&m.kind)
        .ok_or_else(|| AppError::ImportInvalid("tipo d'import".into()))?;
    if m.name.trim().is_empty() {
        return Err(AppError::ImportInvalid("nome dell'abbinamento".into()).into());
    }
    if m.mapping
        .values()
        .any(|f| !f.is_empty() && !kind.all_fields().any(|(k, _)| k == f))
    {
        return Err(AppError::ImportInvalid("campo sconosciuto nell'abbinamento".into()).into());
    }
    current.authorize(ImportPolicy::import, ()).await?;
    let mapping =
        serde_json::to_value(&m.mapping).map_err(|e| AppError::Internal(e.to_string()))?;
    db::table("import_mapping")
        .upsert(
            values! { kind: kind.code(), name: m.name.trim(), mapping: mapping },
            ["tenant_id", "kind", "name"],
            ["mapping"],
        )
        .await?;
    Ok(NoContent)
}

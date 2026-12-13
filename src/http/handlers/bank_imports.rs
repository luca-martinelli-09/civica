//! Gli import di un estratto conto (CSV o XLSX della banca) su un conto bancario.

use crate::http::Query;
use axum::body::Bytes;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;

use crate::actions::bank_statements::{self, BankImport, ImportQuery};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PaymentPolicy;

/// Importa un estratto conto su un conto bancario. Permesso `payment.record`.
#[utoipa::path(post, path = "/bank/imports", tag = "money", params(ImportQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 200, body = BankImport), (status = 400, body = ErrorBody, description = "`import.unreadable`"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Query(q): Query<ImportQuery>,
    body: Bytes,
) -> laravel::Result<Json<BankImport>> {
    // il permesso prima di leggere il file: leggerlo costa
    current.authorize(PaymentPolicy::record, ()).await?;
    Ok(Json(
        bank_statements::import(q.cash_account_id, &body).await?,
    ))
}

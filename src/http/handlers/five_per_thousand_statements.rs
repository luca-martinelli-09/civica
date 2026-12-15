//! I rendiconti del 5 per mille, uno per anno finanziario, anche in PDF e con l'elenco dei
//! giustificativi in Excel.

use axum::response::Response;
use laravel::http::{IntoResponse as _, Json, NoContent};
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::fund_statements::{
    FivePerThousandInput, FivePerThousandList, FivePerThousandStatement, delete_five, five,
    five_list, five_table, save_five,
};
use crate::actions::statements::{entity, letterhead_pdf};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::cash_statements::StatementFormat;
use crate::http::{Query, Valid};
use crate::models::LedgerPolicy;
use crate::tabular::FileFormat;

const PDF: &str = include_str!("../../../templates/five_per_thousand.html");

/// I rendiconti del 5 per mille e gli incassi da cui cominciarne uno. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/five-per-thousand-statements", tag = "ledger", security(("session" = [])),
    responses((status = 200, body = FivePerThousandList)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<FivePerThousandList>> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    Ok(Json(five_list().await?))
}

/// Il rendiconto del 5 per mille di un anno finanziario. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/legal-entities/{legal_entity}/five-per-thousand-statements/{year}", tag = "ledger",
    params(("legal_entity" = Uuid, Path), ("year" = i16, Path), StatementFormat), security(("session" = [])),
    responses((status = 200, description = "Il rendiconto in JSON; `pdf` il rendiconto, `xlsx` e `csv` i giustificativi",
               content((FivePerThousandStatement = "application/json"), (Vec<u8> = "application/octet-stream"))),
              (status = 404, body = ErrorBody),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params((legal_entity, year)): Params<(Uuid, i16)>,
    Query(q): Query<StatementFormat>,
) -> Result<Response, AppError> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    let entity = entity(legal_entity).await?;
    let s = five(&current.tenant.default_locale, entity.id, year).await?;
    match q.format {
        None => Ok(Json(s).into_response().into_http()),
        Some(FileFormat::Pdf) => {
            letterhead_pdf(
                &current.tenant,
                state.pdf_service.as_deref(),
                entity.id,
                PDF,
                "statement",
                json!(s),
                &format!("cinque-per-mille-{year}"),
            )
            .await
        }
        Some(format) => five_table(&s).download(format, None, "").await,
    }
}

/// Crea o modifica il rendiconto del 5 per mille di un anno. Permesso `ledger.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/five-per-thousand-statements/{year}", tag = "ledger",
    params(("legal_entity" = Uuid, Path), ("year" = i16, Path)), request_body = FivePerThousandInput,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`ledger.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params((legal_entity, year)): Params<(Uuid, i16)>,
    Valid(d): Valid<FivePerThousandInput>,
) -> laravel::Result<NoContent> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    let entity = entity(legal_entity).await?;
    save_five(&current.tenant.default_locale, entity.id, year, &d).await?;
    Ok(NoContent)
}

/// Elimina il rendiconto del 5 per mille di un anno; i movimenti restano. Permesso `ledger.manage`.
#[utoipa::path(delete, path = "/legal-entities/{legal_entity}/five-per-thousand-statements/{year}", tag = "ledger",
    params(("legal_entity" = Uuid, Path), ("year" = i16, Path)), security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params((legal_entity, year)): Params<(Uuid, i16)>,
) -> laravel::Result<NoContent> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    delete_five(legal_entity, year).await?;
    Ok(NoContent)
}

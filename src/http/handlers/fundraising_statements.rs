//! I rendiconti delle raccolte pubbliche di fondi occasionali, uno per centro di costo `fundraising`.

use axum::response::Response;
use laravel::http::{IntoResponse as _, Json, NoContent};
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::fund_statements::{
    FundraisingInput, FundraisingStatement, FundraisingSummary, fundraising, fundraising_list,
    fundraising_table, save_fundraising,
};
use crate::actions::statements::{entity, letterhead_pdf};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::cash_statements::StatementFormat;
use crate::http::{Query, Valid};
use crate::models::LedgerPolicy;
use crate::tabular::FileFormat;

const PDF: &str = include_str!("../../../templates/fundraising.html");

/// Le raccolte fondi con entrate e uscite in prima nota. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/fundraising-statements", tag = "ledger", security(("session" = [])),
    responses((status = 200, body = Vec<FundraisingSummary>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<FundraisingSummary>>> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    Ok(Json(
        fundraising_list(&current.tenant.default_locale).await?,
    ))
}

/// Il rendiconto di una raccolta fondi. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/legal-entities/{legal_entity}/fundraising-statements/{cost_center}", tag = "ledger",
    params(("legal_entity" = Uuid, Path), ("cost_center" = Uuid, Path), StatementFormat), security(("session" = [])),
    responses((status = 200, description = "Il rendiconto in JSON; con `format` il file",
               content((FundraisingStatement = "application/json"), (Vec<u8> = "application/octet-stream"))),
              (status = 404, body = ErrorBody),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params((legal_entity, cost_center)): Params<(Uuid, Uuid)>,
    Query(q): Query<StatementFormat>,
) -> Result<Response, AppError> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    let entity = entity(legal_entity).await?;
    let s = fundraising(&current.tenant.default_locale, entity.id, cost_center).await?;
    match q.format {
        None => Ok(Json(s).into_response().into_http()),
        Some(FileFormat::Pdf) => {
            let table = fundraising_table(&s);
            letterhead_pdf(
                &current.tenant,
                state.pdf_service.as_deref(),
                entity.id,
                PDF,
                "statement",
                json!(s),
                &table.name,
            )
            .await
        }
        Some(format) => fundraising_table(&s).download(format, None, "").await,
    }
}

/// Testi, durata e voci dei movimenti di una raccolta. Permesso `ledger.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/fundraising-statements/{cost_center}", tag = "ledger",
    params(("legal_entity" = Uuid, Path), ("cost_center" = Uuid, Path)), request_body = FundraisingInput,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`ledger.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params((legal_entity, cost_center)): Params<(Uuid, Uuid)>,
    Valid(d): Valid<FundraisingInput>,
) -> laravel::Result<NoContent> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    let entity = entity(legal_entity).await?;
    save_fundraising(&current.tenant.default_locale, entity.id, cost_center, &d).await?;
    Ok(NoContent)
}

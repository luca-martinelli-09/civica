//! Il rendiconto per cassa degli ETS (modello D, DM 5 marzo 2020) di ogni esercizio, composto dalla
//! prima nota, anche in PDF e in Excel.

use axum::response::Response;
use laravel::http::{IntoResponse as _, Json, NoContent};
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::statements::{
    self, CashStatement, CashStatementNotes, CashStatementYear, cash_statement, cash_table, entity,
};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::{Query, Valid};
use crate::models::LedgerPolicy;
use crate::tabular::FileFormat;

const PDF: &str = include_str!("../../../templates/cash_statement.html");

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StatementFormat {
    /// `csv`, `xlsx` o `pdf`; senza, JSON.
    #[param(nullable, value_type = Option<String>)]
    pub format: Option<FileFormat>,
}

/// Gli esercizi con dei movimenti, per entità, dal più recente. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/cash-statements", tag = "ledger", security(("session" = [])),
    responses((status = 200, body = Vec<CashStatementYear>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<CashStatementYear>>> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    Ok(Json(
        statements::years(&current.tenant.default_locale).await?,
    ))
}

/// Il rendiconto per cassa di un esercizio, col precedente a confronto. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/legal-entities/{legal_entity}/cash-statements/{year}", tag = "ledger",
    params(("legal_entity" = Uuid, Path), ("year" = i16, Path), StatementFormat), security(("session" = [])),
    responses((status = 200, description = "Il rendiconto in JSON; con `format` il file",
               content((CashStatement = "application/json"), (Vec<u8> = "application/octet-stream"))),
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
    let s = cash_statement(&current.tenant.default_locale, &entity, year).await?;
    match q.format {
        None => Ok(Json(s).into_response().into_http()),
        Some(FileFormat::Pdf) => {
            let table = cash_table(&s);
            statements::letterhead_pdf(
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
        Some(format) => cash_table(&s).download(format, None, "").await,
    }
}

/// Costi e proventi figurativi e annotazioni del rendiconto. Permesso `ledger.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/cash-statements/{year}", tag = "ledger",
    params(("legal_entity" = Uuid, Path), ("year" = i16, Path)), request_body = CashStatementNotes,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params((legal_entity, year)): Params<(Uuid, i16)>,
    Valid(notes): Valid<CashStatementNotes>,
) -> laravel::Result<NoContent> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    let entity = entity(legal_entity).await?;
    statements::period(year, entity.fiscal_year_start_month)?;
    statements::save_cash_notes(entity.id, year, &notes).await?;
    Ok(NoContent)
}

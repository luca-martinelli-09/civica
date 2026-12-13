//! Riconciliazione bancaria (analisi M7). L'estratto conto (CSV o XLSX della banca) si importa su
//! un conto bancario dell'entità: i movimenti già visti su quel conto si saltano (impronta di data,
//! importo e descrizione). Ogni entrata si abbina da sola a un bonifico già registrato con lo stesso
//! importo e una data vicina; se non c'è, si propone la rata aperta con lo stesso residuo e il
//! cognome nella causale, e la segreteria conferma (`bank_transaction_matches`). Le altre righe si
//! assegnano a mano (`bank_transaction_assignments`).

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::bank_statements::{self, BankTransaction, BankTransactionPage, ListQuery};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PaymentPolicy;
use crate::pagination::PageQuery;

/// Movimenti dell'estratto conto, dai più recenti e a pagine, con le proposte per le entrate da
/// abbinare. Permesso `payment.record`.
#[utoipa::path(get, path = "/bank/transactions", tag = "money", params(ListQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = BankTransactionPage),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<ListQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<BankTransactionPage>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    Ok(Json(bank_statements::page(&q, &page).await?))
}

/// Una riga dell'estratto, con le proposte se è un'entrata da abbinare: la pagina
/// dell'abbinamento. Permesso `payment.record`.
#[utoipa::path(get, path = "/bank/transactions/{transaction}", tag = "money",
    params(("transaction" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = BankTransaction), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<BankTransaction>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    Ok(Json(bank_statements::transaction(id).await?))
}

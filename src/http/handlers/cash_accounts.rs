//! Conti di cassa e banca con il saldo a una data.

use crate::http::Query;
use crate::http::Valid;
use chrono::NaiveDate;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::ledger::{balances, invalid};
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::LedgerPolicy;
use crate::support::time::to_naive;

/// Metodi che un conto può raccogliere: quelli degli incassi e dei rimborsi.
const METHODS: &[&str] = &[
    "cash",
    "bank_transfer",
    "card",
    "paypal",
    "pos",
    "check",
    "voucher",
    "other",
];

#[derive(Serialize, utoipa::ToSchema)]
pub struct CashAccount {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    /// `cash` o `bank`.
    pub kind: String,
    pub name: String,
    pub methods: Vec<String>,
    pub active: bool,
    /// Il saldo d'apertura in vigore alla data chiesta.
    pub opening_on: Option<NaiveDate>,
    pub opening_cents: i64,
    /// Saldo alla fine della data chiesta: apertura più i movimenti da quel giorno.
    pub balance_cents: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CashAccounts {
    pub on: NaiveDate,
    pub accounts: Vec<CashAccount>,
    /// Movimenti fino a quella data che non finiscono su nessun conto (metodo non assegnato).
    pub unassigned: i64,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct BalanceQuery {
    /// Data del saldo; predefinita oggi.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub on: Option<laravel::time::civil::Date>,
}

/// I conti con il saldo a una data, da confrontare con l'estratto. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/cash-accounts", tag = "ledger", params(BalanceQuery), security(("session" = [])),
    responses((status = 200, body = CashAccounts)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<BalanceQuery>,
) -> laravel::Result<Json<CashAccounts>> {
    let on =
        q.on.map(to_naive)
            .unwrap_or_else(crate::tenancy::today_offline);
    current.authorize(LedgerPolicy::manage, ()).await?;
    let (rows, unassigned) = balances(&current.tenant.default_locale, on).await?;
    let accounts = rows
        .into_iter()
        .map(
            |((id, legal_entity_id, kind, name, methods, active, opening_on, opening), balance)| {
                CashAccount {
                    id,
                    legal_entity_id,
                    kind,
                    name,
                    methods: methods.0,
                    active,
                    opening_on,
                    opening_cents: opening.unwrap_or(0),
                    balance_cents: balance,
                }
            },
        )
        .collect();
    Ok(Json(CashAccounts {
        on,
        accounts,
        unassigned,
    }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CashAccountInput {
    pub legal_entity_id: Uuid,
    /// `cash` o `bank`.
    pub kind: String,
    pub name: String,
    pub methods: Vec<String>,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

fn check_account(a: &CashAccountInput) -> Result<(), AppError> {
    if !["cash", "bank"].contains(&a.kind.as_str()) || a.name.trim().is_empty() {
        return Err(invalid("tipo e nome del conto"));
    }
    if let Some(m) = a.methods.iter().find(|m| !METHODS.contains(&m.as_str())) {
        return Err(invalid(format!("metodo {m}")));
    }
    Ok(())
}

/// Un conto di cassa o banca. Permesso `ledger.manage`.
#[utoipa::path(post, path = "/cash-accounts", tag = "ledger", request_body = CashAccountInput,
    security(("session" = [])), responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(a): Valid<CashAccountInput>,
) -> laravel::Result<Created<crate::http::handlers::structure::Saved>> {
    check_account(&a)?;
    current.authorize(LedgerPolicy::manage, ()).await?;
    let id = crate::actions::data::cash_accounts::create(
        a.legal_entity_id,
        &a.kind,
        a.name.trim(),
        &a.methods,
        a.active,
    )
    .await?;
    Ok(Created(crate::http::handlers::structure::Saved { id }))
}

/// Modifica un conto. Permesso `ledger.manage`.
#[utoipa::path(put, path = "/cash-accounts/{cash_account}", tag = "ledger", params(("cash_account" = Uuid, Path)),
    request_body = CashAccountInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(a): Valid<CashAccountInput>,
) -> laravel::Result<NoContent> {
    check_account(&a)?;
    current.authorize(LedgerPolicy::manage, ()).await?;
    let done = crate::actions::data::cash_accounts::update(
        id,
        &a.kind,
        a.name.trim(),
        &a.methods,
        a.active,
    )
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

/// Elimina un conto senza movimenti, con i suoi saldi d'apertura. Permesso `ledger.manage`.
#[utoipa::path(delete, path = "/cash-accounts/{cash_account}", tag = "ledger", params(("cash_account" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`cash_account.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    removals::remove("cash_account", id, "cash_account.in_use").await?;
    Ok(NoContent)
}

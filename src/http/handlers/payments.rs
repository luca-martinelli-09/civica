//! Incassi registrati dalla segreteria (contanti, bonifico, POS, assegno) e ripartiti sulle rate,
//! dalla più vecchia (analisi M6, M7). Il vincolo differito del database impedisce di coprire una
//! rata o di ripartire un incasso oltre il suo importo; gli incassi online arrivano con i provider.

use crate::http::{Query, Valid};
use laravel::http::{Created, NoContent};
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use laravel::model::create;

use crate::AppState;
use crate::actions::payments::{MANUAL_METHODS, allocate, allocate_to};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};
use crate::support::time::to_naive;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PaymentInput {
    /// Chi paga: serve sulla ricevuta per la detrazione. Assente per un voucher o un ente che paga.
    #[serde(default)]
    pub payer_person_id: Option<Uuid>,
    /// L'organizzazione che paga: per un voucher (Comune, Regione, borsa di studio) o un ente socio.
    #[serde(default)]
    pub payer_organization_id: Option<Uuid>,
    /// `cash`, `bank_transfer`, `pos`, `check`, `paypal`, `credit`, `voucher` (quota pagata da terzi), `other`.
    pub method: String,
    pub amount_cents: i64,
    #[schema(value_type = NaiveDate)]
    pub received_on: laravel::time::civil::Date,
    #[serde(default)]
    pub note: Option<String>,
    /// Rate da coprire: l'importo va alle più vecchie per prime.
    pub installment_ids: Vec<Uuid>,
    /// Emette subito la ricevuta (predefinito).
    #[serde(default = "yes")]
    pub issue_receipt: bool,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PaymentSaved {
    pub id: Uuid,
    /// Ricevuta emessa con l'incasso.
    pub receipt: Option<crate::actions::receipts::Receipt>,
    /// Rate pagate per intero con questo incasso.
    pub settled: usize,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PaymentPeriod {
    #[param(value_type = NaiveDate)]
    pub from: laravel::time::civil::Date,
    #[param(value_type = NaiveDate)]
    pub to: laravel::time::civil::Date,
}

/// Incassi ricevuti nel periodo, con ricevuta, note di credito e cosa se ne può fare: le azioni
/// della prima nota sono le stesse della scheda. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/payments", tag = "money", params(PaymentPeriod), security(("session" = [])),
    responses((status = 200, body = Vec<crate::actions::payments::PersonPayment>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<PaymentPeriod>,
) -> laravel::Result<laravel::http::Json<Vec<crate::actions::payments::PersonPayment>>> {
    current
        .authorize(crate::models::LedgerPolicy::manage, ())
        .await?;
    let rows = crate::actions::payments::in_period(to_naive(q.from), to_naive(q.to)).await?;
    Ok(laravel::http::Json(rows))
}

/// Registra un incasso manuale e lo ripartisce sulle rate scelte, dalla più vecchia.
/// Permesso `payment.record`.
#[utoipa::path(post, path = "/payments", tag = "money", request_body = PaymentInput,
    security(("session" = [])),
    responses((status = 201, body = PaymentSaved),
              (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: axum::http::HeaderMap,
    Valid(p): Valid<PaymentInput>,
) -> laravel::Result<Created<PaymentSaved>> {
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    Ok(Created(record(&current, &p, &origin).await?))
}

/// Elimina per sempre un incasso manuale registrato per errore: le rate tornano da pagare, un
/// bonifico dell'estratto conto torna da abbinare. Con ricevuta, rimborsi, credito o chiusura di cassa,
/// o se è online, non si elimina: si annulla o si rimborsa. Permesso `payment.void`.
#[utoipa::path(delete, path = "/payments/{payment}", tag = "money", params(("payment" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`payment.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(PaymentPolicy::void, ()).await?;
    crate::actions::movement_edits::delete_payment(id).await?;
    Ok(NoContent)
}

/// Registra un incasso manuale (vedi `store`); lo usa anche il pagamento in blocco delle rate.
pub(crate) async fn record(
    current: &CurrentAccount,
    p: &PaymentInput,
    origin: &str,
) -> Result<PaymentSaved, AppError> {
    let invalid = |d: &str| AppError::PaymentInvalid(d.into());
    if !MANUAL_METHODS.contains(&p.method.as_str()) {
        return Err(invalid("metodo"));
    }
    if p.amount_cents <= 0 || p.installment_ids.is_empty() {
        return Err(invalid("importo e rate"));
    }
    // il voucher lo paga un'organizzazione, il credito una persona; il resto l'una o l'altra
    // (un ente socio paga da sé)
    let payer_ok = match p.method.as_str() {
        "voucher" => p.payer_organization_id.is_some() && p.payer_person_id.is_none(),
        "credit" => p.payer_person_id.is_some() && p.payer_organization_id.is_none(),
        _ => p.payer_person_id.is_some() != p.payer_organization_id.is_some(),
    };
    if !payer_ok {
        return Err(invalid("chi paga: una persona o un'organizzazione"));
    }
    current.authorize(PaymentPolicy::record, ()).await?;
    // la ricevuta prende questa data e il numero del suo anno: un 2062 scritto per errore aprirebbe
    // una serie nuova
    if to_naive(p.received_on) > crate::tenancy::today().await? {
        return Err(invalid("data dell'incasso nel futuro"));
    }
    if let Some(payer) = p.payer_person_id {
        crate::actions::checks::enforce(payer, "payment").await?;
    }
    // residuo di ogni rata, bloccata per l'incasso; prima le più vecchie
    let open = crate::actions::data::payments::lock_open(&p.installment_ids).await?;
    if open.len() != p.installment_ids.len() {
        return Err(invalid("rata annullata o sconosciuta"));
    }
    let entity = open[0].2;
    if open.iter().any(|(_, _, e)| *e != entity) {
        return Err(invalid("rate di entità diverse: un incasso per entità"));
    }
    let dues: Vec<(Uuid, i64)> = open.iter().map(|(id, due, _)| (*id, *due)).collect();
    let parts = allocate(p.amount_cents, &dues).map_err(AppError::PaymentInvalid)?;
    let id = create!(models::Payment {
        legal_entity_id: entity,
        payer_person_id: p.payer_person_id,
        method: &p.method,
        amount_cents: p.amount_cents,
        status: "succeeded",
        received_on: p.received_on,
        recorded_by_account_id: current.id,
        note: p
            .note
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned),
        payer_organization_id: p.payer_organization_id,
    })
    .await
    .map_err(|e| {
        if laravel::db::is_foreign_key_violation(&e) {
            invalid("organizzazione sconosciuta")
        } else {
            e.into()
        }
    })?
    .id;
    if let (true, Some(payer)) = (p.method == "credit", p.payer_person_id) {
        // il credito non muove denaro: si scala dal conto del pagante, e niente nuova ricevuta
        current.authorize(PaymentPolicy::use_credit, ()).await?;
        let (account, balance) = crate::actions::credit::account(payer, entity).await?;
        if balance < p.amount_cents {
            return Err(invalid("credito insufficiente"));
        }
        create!(models::PrepaidEntry {
            prepaid_account_id: account,
            amount_cents: -p.amount_cents,
            origin: "use",
            payment_id: id,
        })
        .await?;
    }
    allocate_to(id, &parts).await?;
    let settled = parts
        .iter()
        .filter(|(i, a)| dues.iter().any(|(d, due)| d == i && due == a))
        .count();
    // né il credito né il voucher sono denaro della famiglia: niente ricevuta
    let receipt = if p.issue_receipt && p.method != "credit" && p.method != "voucher" {
        Some(crate::actions::receipts::issue(&current.tenant, id, origin).await?)
    } else {
        None
    };
    crate::booking_flow::confirm_paid(id).await?;
    crate::membership_fees::confirm_paid(id).await?;
    Ok(PaymentSaved {
        id,
        receipt,
        settled,
    })
}

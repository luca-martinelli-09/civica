//! Annullo di un incasso manuale registrato per errore.

use crate::http::Valid;
use crate::sql::Fetch as _;
use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use laravel::db::{self, col, values};
use laravel::model::{create, update};

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct VoidInput {
    pub reason: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Voided {
    /// Nota di credito che storna la ricevuta dell'incasso annullato.
    pub credit_note: Option<crate::actions::fiscal::CreditNote>,
    /// Avviso: annulla chi ha registrato l'incasso (separazione dei compiti).
    pub warning: Option<String>,
}

/// Annulla un incasso manuale registrato per errore: non si cancella, passa ad annullato con motivo
/// e autore. Le rate tornano da pagare, la ricevuta si storna con una nota di credito, un pagamento
/// col credito torna sul conto, un bonifico dell'estratto conto torna da abbinare. Permesso
/// `payment.void`.
#[utoipa::path(post, path = "/payments/{payment}/void", tag = "money", params(("payment" = Uuid, Path)),
    request_body = VoidInput, security(("session" = [])),
    responses((status = 200, body = Voided), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody, description = "incasso sconosciuto o non concluso")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(id): Params<Uuid>,
    Valid(v): Valid<VoidInput>,
) -> laravel::Result<Json<Voided>> {
    let invalid = |d: &str| AppError::PaymentInvalid(d.into());
    let reason = v.reason.trim();
    if reason.is_empty() {
        return Err(invalid("motivo dell'annullo").into());
    }
    current.authorize(PaymentPolicy::void, ()).await?;
    // SQL: lucchetto sull'incasso insieme al rimborsato, in una sola lettura
    let (entity, payer, method, amount, provider, closing, recorded_by, refunded): VoidRow =
        crate::sql::query(
            "select legal_entity_id, payer_person_id, method, amount_cents, provider, cash_closing_id,
                    recorded_by_account_id,
                    (select coalesce(sum(amount_cents), 0) from refund r where r.payment_id = p.id)::bigint
             from payment p where id = $1 and status = 'succeeded' for update",
        )
        .bind(id).optional()
        .await?
        .ok_or(AppError::NotFound)?;
    if provider.is_some() {
        return Err(invalid("pagamento online: si rimborsa tramite il provider").into());
    }
    if closing.is_some() {
        return Err(invalid("l'incasso è già in una chiusura di cassa").into());
    }
    if refunded > 0 {
        return Err(invalid("l'incasso ha già dei rimborsi").into());
    }
    // le ripartizioni di un incasso annullato non contano più: le rate tornano da pagare
    update!(models::Payment::query().filter(models::Payment::id.eq(id)) {
        status: "cancelled",
        void_reason: reason,
        voided_at: laravel::now().timestamp(),
        voided_by_account_id: current.id,
    })
    .await?;
    db::table("bank_transaction")
        .filter(col("payment_id").eq(id))
        .update(values! { payment_id: None::<Uuid>, matched_at: None::<laravel::time::Timestamp> })
        .await?;
    if method == "credit"
        && let Some(payer) = payer
    {
        let (account, _) = crate::actions::credit::account(payer, entity).await?;
        create!(models::PrepaidEntry {
            prepaid_account_id: account,
            amount_cents: amount,
            origin: "manual",
            payment_id: id,
            note: format!("Annullo: {reason}"),
        })
        .await?;
    }
    let credit_note = match crate::actions::credit::receipt_left(id).await? {
        Some((receipt, left)) if left > 0 => {
            let origin = crate::tenancy::origin(&headers, state.secure_cookies);
            Some(
                crate::actions::fiscal::issue_credit_note(
                    &origin,
                    receipt,
                    Some(left),
                    &format!("Annullo dell'incasso: {reason}"),
                )
                .await?,
            )
        }
        _ => None,
    };
    // shortcut: la separazione dei compiti è un avviso; il blocco arriva coi controlli sulle operazioni
    let warning = (recorded_by == Some(current.id)).then(|| {
        "annulla chi ha registrato l'incasso: meglio che lo faccia un'altra persona".into()
    });
    Ok(Json(Voided {
        credit_note,
        warning,
    }))
}

/// Entità, pagante, metodo, importo, provider, chiusura di cassa, chi l'ha registrato, rimborsato.
type VoidRow = (
    Uuid,
    Option<Uuid>,
    String,
    i64,
    Option<String>,
    Option<Uuid>,
    Option<Uuid>,
    i64,
);

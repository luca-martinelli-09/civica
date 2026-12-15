//! PayPal con il conto Business di ogni entità (API Orders v2): le chiavi dell'app PayPal stanno in
//! `payment_provider_account`, il segreto cifrato con la chiave dell'ente. Chi paga approva
//! l'ordine sulla pagina di PayPal; i soldi si muovono solo quando lo incassiamo noi (`capture`):
//! al ritorno sul sito, o dal controllo periodico degli incassi in attesa se la pagina si è chiusa
//! prima. Lo stato si chiede sempre a PayPal, così non serve un webhook da configurare.
//! I rimborsi si fanno dal sito di PayPal e qui si registrano a mano.

use laravel::http::client;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::actions::providers::{Outcome, OutcomeFuture, PaymentProvider, encode, return_url};
use crate::error::AppError;
use crate::models::PaymentProviderAccount;
use crate::sql::Fetch as _;

const CONTEXT: &str = "payment_provider.secret";

/// Le chiavi di un'entità, in chiaro solo in memoria.
pub struct Keys {
    pub environment: String,
    pub client_id: String,
    pub secret: String,
}

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::Internal(format!("PayPal: {e}"))
}

/// L'indirizzo dell'API: `PAYPAL_API_BASE` (un finto, nei test) vale per entrambi gli ambienti.
fn base(state: &AppState, environment: &str) -> String {
    match (&state.paypal_api_base, environment) {
        (Some(base), _) => base.to_string(),
        (None, "live") => "https://api-m.paypal.com".into(),
        (None, _) => "https://api-m.sandbox.paypal.com".into(),
    }
}

/// Le chiavi PayPal dell'entità, se l'ha collegato.
pub async fn keys_of(state: &AppState, entity: Uuid) -> Result<Option<Keys>, AppError> {
    let Some(a) = PaymentProviderAccount::query()
        .filter(PaymentProviderAccount::legal_entity_id.eq(entity))
        .filter(PaymentProviderAccount::provider.eq("paypal"))
        .first()
        .await?
    else {
        return Ok(None);
    };
    let secret =
        crate::crypto::decrypt(&state.master_key, a.tenant_id, CONTEXT, &a.secret_enc).await?;
    Ok(Some(Keys {
        environment: a.environment,
        client_id: a.client_id,
        secret: String::from_utf8(secret).map_err(failed)?,
    }))
}

/// Salva le chiavi dell'entità, dopo averle provate su PayPal.
pub async fn save(
    state: &AppState,
    tenant: Uuid,
    entity: Uuid,
    keys: &Keys,
) -> Result<(), AppError> {
    token(state, keys).await?;
    let secret =
        crate::crypto::encrypt(&state.master_key, tenant, CONTEXT, keys.secret.as_bytes()).await?;
    // SQL: upsert sul vincolo di un conto per entità e provider
    crate::sql::query(
        "insert into payment_provider_account (legal_entity_id, provider, environment, client_id, secret_enc)
         values ($1, 'paypal', $2, $3, $4)
         on conflict (tenant_id, legal_entity_id, provider) do update
            set environment = excluded.environment, client_id = excluded.client_id, secret_enc = excluded.secret_enc",
    )
    .bind(entity)
    .bind(&keys.environment)
    .bind(&keys.client_id)
    .bind(secret)
    .exec()
    .await?;
    Ok(())
}

/// Il token d'accesso; chiavi sbagliate sono un errore di chi le ha scritte.
// shortcut: un token a richiesta, senza tenerlo in memoria: da rivedere con molti pagamenti al minuto
async fn token(state: &AppState, keys: &Keys) -> Result<String, AppError> {
    let response = client::post(format!(
        "{}/v1/oauth2/token",
        base(state, &keys.environment)
    ))
    .basic_auth(&keys.client_id, &keys.secret)
    .form([("grant_type", "client_credentials")])
    .await
    .map_err(failed)?;
    if !response.successful() {
        return Err(AppError::PaymentInvalid(
            "PayPal non accetta queste chiavi: controlla client ID, secret e ambiente".into(),
        ));
    }
    let body: Value = response.json().map_err(failed)?;
    body["access_token"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| failed("risposta senza token"))
}

/// 1234 → `12.34`, come lo vuole PayPal.
fn amount(cents: i64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

/// `0.87` → 87; un importo che non si legge vale zero (è solo la commissione).
fn cents(text: &str) -> i64 {
    let (whole, part) = text.split_once('.').unwrap_or((text, "0"));
    match (
        whole.parse::<i64>(),
        format!("{part:0<2}")[..2].parse::<i64>(),
    ) {
        (Ok(w), Ok(p)) => w * 100 + p,
        _ => 0,
    }
}

/// Crea l'ordine: (identificativo, pagina di PayPal dove si approva).
pub async fn create_order(
    state: &AppState,
    keys: &Keys,
    payment: Uuid,
    amount_cents: i64,
    origin: &str,
    back: &str,
) -> Result<(String, String), AppError> {
    let bearer = token(state, keys).await?;
    let response = client::post(format!(
        "{}/v2/checkout/orders",
        base(state, &keys.environment)
    ))
    .token(&bearer)
    // lo stesso incasso non crea due ordini
    .header("PayPal-Request-Id", payment.to_string())
    .json(json!({
        "intent": "CAPTURE",
        "purchase_units": [{
            "custom_id": payment,
            "description": "Quote e rette",
            "amount": {"currency_code": "EUR", "value": amount(amount_cents)},
        }],
        "payment_source": {"paypal": {"experience_context": {
            // il ritorno passa da noi, che incassiamo l'ordine approvato
            "return_url": format!("{origin}/api/paypal/return?back={}", encode(back)),
            "cancel_url": return_url(origin, back, "annullato"),
            "user_action": "PAY_NOW",
            "shipping_preference": "NO_SHIPPING",
            // niente pagamenti che si confermano giorni dopo
            "payment_method_preference": "IMMEDIATE_PAYMENT_REQUIRED",
        }}},
    }))
    .await
    .map_err(failed)?;
    let ok = response.successful();
    let body: Value = response.json().map_err(failed)?;
    if !ok {
        return Err(AppError::PaymentInvalid(format!(
            "PayPal: {}",
            body["message"].as_str().unwrap_or("errore")
        )));
    }
    let page = body["links"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|l| l["rel"] == "payer-action" || l["rel"] == "approve")
        .and_then(|l| l["href"].as_str());
    match (body["id"].as_str(), page) {
        (Some(id), Some(page)) => Ok((id.into(), page.into())),
        _ => Err(failed("ordine senza pagina di pagamento")),
    }
}

/// L'esito dell'incasso scritto nell'ordine, se c'è.
fn captured(order: &Value) -> Option<Outcome> {
    let capture = &order["purchase_units"][0]["payments"]["captures"][0];
    match capture["status"].as_str()? {
        "COMPLETED" | "PARTIALLY_REFUNDED" | "REFUNDED" => Some(Outcome::Succeeded {
            fee_cents: capture["seller_receivable_breakdown"]["paypal_fee"]["value"]
                .as_str()
                .map_or(0, cents),
        }),
        "DECLINED" | "FAILED" => Some(Outcome::Failed),
        _ => Some(Outcome::Pending),
    }
}

/// PayPal come provider: lo stato di un ordine, incassandolo se chi paga l'ha approvato.
pub struct PaypalProvider(pub AppState);

impl PaypalProvider {
    async fn settle(&self, order: &str) -> Result<Outcome, AppError> {
        // SQL: l'entità dell'incasso e se c'è ancora qualcosa da pagare (la prenotazione può essere
        // scaduta mentre si approvava: allora non si incassa)
        let (entity, due): (Uuid, bool) = crate::sql::query(
            "select p.legal_entity_id,
                    p.status = 'pending' and exists (select 1 from payment_allocation pa
                        join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
                        join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
                        where pa.payment_id = p.id and i.cancelled_at is null and c.cancelled_at is null)
             from payment p where p.provider = 'paypal' and p.provider_ref = $1",
        )
        .bind(order)
        .optional()
        .await?
        .ok_or(AppError::NotFound)?;
        let keys = keys_of(&self.0, entity)
            .await?
            .ok_or_else(|| failed("entità non collegata"))?;
        let bearer = token(&self.0, &keys).await?;
        let url = format!(
            "{}/v2/checkout/orders/{order}",
            base(&self.0, &keys.environment)
        );
        let read = async || -> Result<Value, AppError> {
            client::get(&url)
                .token(&bearer)
                .ensure_successful()
                .await
                .and_then(|r| r.json())
                .map_err(failed)
        };
        let found = read().await?;
        if let Some(outcome) = captured(&found) {
            return Ok(outcome);
        }
        match found["status"].as_str() {
            Some("VOIDED") => return Ok(Outcome::Cancelled),
            Some("APPROVED") if due => {}
            Some("APPROVED") => return Ok(Outcome::Cancelled),
            _ => return Ok(Outcome::Pending),
        }
        let response = client::post(format!("{url}/capture"))
            .token(&bearer)
            // due controlli insieme non incassano due volte
            .header("PayPal-Request-Id", order)
            .header("Prefer", "return=representation")
            .json(json!({}))
            .await
            .map_err(failed)?;
        if response.successful() {
            let done: Value = response.json().map_err(failed)?;
            return Ok(captured(&done).unwrap_or(Outcome::Pending));
        }
        // già incassato da un altro giro, o carta rifiutata (chi paga può riprovare): lo dice l'ordine
        tracing::warn!(order, status = %response.status(), "ordine PayPal non incassato");
        Ok(captured(&read().await?).unwrap_or(Outcome::Pending))
    }
}

impl PaymentProvider for PaypalProvider {
    fn name(&self) -> &'static str {
        "paypal"
    }

    fn status(&self, reference: String, _account: Option<String>) -> OutcomeFuture {
        let provider = Self(self.0.clone());
        Box::pin(async move { provider.settle(&reference).await.map_err(|e| e.to_string()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn importi() {
        assert_eq!(amount(5), "0.05");
        assert_eq!(amount(123_456), "1234.56");
        assert_eq!(cents("0.87"), 87);
        assert_eq!(cents("12"), 1200);
        assert_eq!(cents("1.5"), 150);
        assert_eq!(cents("boh"), 0);
    }
}

//! Stripe con il conto di ogni entità: la sua chiave (con restrizioni o segreta) sta in
//! `payment_provider_account`, cifrata. Un pagamento è una Checkout Session su quel conto, solo con
//! carta (l'esito è immediato), che Stripe fa scadere al più dopo 24 ore. L'esito si chiede sempre
//! a Stripe, al ritorno sul sito o dal controllo periodico: così non serve un webhook da
//! configurare. I rimborsi si fanno dal sito di Stripe e qui si registrano a mano.

use chrono::{DateTime, Duration, Utc};
use laravel::http::client;
use serde_json::Value;
use uuid::Uuid;

use crate::AppState;
use crate::actions::provider_accounts::{Keys, keys_of};
use crate::actions::providers::{Outcome, OutcomeFuture, PaymentProvider, encode, return_url};
use crate::error::AppError;
use crate::sql::Fetch as _;

const API: &str = "https://api.stripe.com/v1";

fn failed(e: impl std::fmt::Display) -> AppError {
    AppError::Internal(format!("Stripe: {e}"))
}

/// L'indirizzo dell'API: `STRIPE_API_BASE` (un finto, nei test) al posto di quello vero.
fn base(state: &AppState) -> &str {
    state.stripe_api_base.as_deref().unwrap_or(API)
}

/// Le chiavi da quella scritta: l'ambiente lo dice il prefisso, e se ne tiene in chiaro solo la fine.
pub fn keys_from(secret: &str) -> Result<Keys, AppError> {
    let environment = match secret.split('_').collect::<Vec<_>>()[..] {
        ["rk" | "sk", "test", _, ..] => "sandbox",
        ["rk" | "sk", "live", _, ..] => "live",
        _ => {
            return Err(AppError::PaymentInvalid(
                "la chiave di Stripe comincia con rk_ o sk_ (quella pk_ è pubblica e non basta)"
                    .into(),
            ));
        }
    };
    let end: Vec<char> = secret.chars().rev().take(4).collect();
    Ok(Keys {
        environment: environment.into(),
        client_id: format!(
            "{}…{}",
            secret.chars().take(8).collect::<String>(),
            end.iter().rev().collect::<String>()
        ),
        secret: secret.into(),
    })
}

async fn post(
    state: &AppState,
    keys: &Keys,
    path: &str,
    form: &[(&str, String)],
) -> Result<Value, AppError> {
    let response = client::post(format!("{}{path}", base(state)))
        .basic_auth(&keys.secret, "")
        .form(form)
        .await
        .map_err(failed)?;
    let body: Value = response.json().map_err(failed)?;
    if !response.successful() {
        let message = body["error"]["message"].as_str().unwrap_or("errore");
        return Err(AppError::PaymentInvalid(format!("Stripe: {message}")));
    }
    Ok(body)
}

/// Prova la chiave aprendo e chiudendo una sessione da un euro: dice anche se il permesso manca o
/// se il conto non può ancora incassare. Nessuno paga niente.
pub async fn try_keys(state: &AppState, keys: &Keys) -> Result<(), AppError> {
    let expires = expiry_by(crate::support::time::now_utc());
    let origin = format!("https://{}", state.base_domain);
    let (id, _) = checkout_session(state, keys, Uuid::new_v4(), 100, &origin, "/", expires).await?;
    post(state, keys, &format!("/checkout/sessions/{id}/expire"), &[]).await?;
    Ok(())
}

/// La commissione di Stripe su un pagamento riuscito, dalla transazione di saldo del suo addebito.
/// Se Stripe non la dice l'incasso vale lo stesso, senza commissione.
async fn fee_of(state: &AppState, keys: &Keys, payment_intent: &str) -> i64 {
    let fetched = async {
        client::get(format!("{}/payment_intents/{payment_intent}", base(state)))
            .query([("expand[]", "latest_charge.balance_transaction")])
            .basic_auth(&keys.secret, "")
            .ensure_successful()
            .await?
            .json::<Value>()
    }
    .await;
    match fetched {
        Ok(intent) => intent["latest_charge"]["balance_transaction"]["fee"]
            .as_i64()
            .unwrap_or(0),
        Err(e) => {
            tracing::warn!(error = %e, "commissione Stripe non letta");
            0
        }
    }
}

/// Scadenza più lontana di una Checkout Session: Stripe accetta da 30 minuti a 24 ore.
pub(crate) fn longest_expiry() -> DateTime<Utc> {
    crate::support::time::now_utc() + Duration::hours(23) + Duration::minutes(55)
}

/// Scadenza per pagare entro `by`: mai prima di 30 minuti, il minimo di Stripe.
pub(crate) fn expiry_by(by: DateTime<Utc>) -> DateTime<Utc> {
    by.max(crate::support::time::now_utc() + Duration::minutes(31))
}

/// Checkout Session sul conto dell'entità: (identificativo, pagina di pagamento).
pub(crate) async fn checkout_session(
    state: &AppState,
    keys: &Keys,
    payment: Uuid,
    amount: i64,
    origin: &str,
    back: &str,
    expires: DateTime<Utc>,
) -> Result<(String, String), AppError> {
    let session = post(
        state,
        keys,
        "/checkout/sessions",
        &[
            ("mode", "payment".into()),
            // solo carta: niente pagamenti che si confermano giorni dopo
            ("payment_method_types[0]", "card".into()),
            ("line_items[0][quantity]", "1".into()),
            ("line_items[0][price_data][currency]", "eur".into()),
            ("line_items[0][price_data][unit_amount]", amount.to_string()),
            (
                "line_items[0][price_data][product_data][name]",
                "Quote e rette".into(),
            ),
            // il ritorno passa da noi, che chiediamo l'esito; la sessione la scrive Stripe
            (
                "success_url",
                format!(
                    "{origin}/api/stripe/return?back={}&session={{CHECKOUT_SESSION_ID}}",
                    encode(back)
                ),
            ),
            ("cancel_url", return_url(origin, back, "annullato")),
            ("expires_at", expires.timestamp().to_string()),
            ("client_reference_id", payment.to_string()),
        ],
    )
    .await?;
    let field = |name: &str| {
        session[name]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| failed(format!("sessione senza {name}")))
    };
    Ok((field("id")?, field("url")?))
}

/// Stripe come provider: lo stato di una Checkout Session sul conto dell'entità.
pub struct StripeProvider(pub AppState);

impl StripeProvider {
    async fn read(&self, reference: &str) -> Result<Outcome, AppError> {
        // SQL: l'entità dell'incasso con quel riferimento
        let entity: Uuid = crate::sql::query(
            "select legal_entity_id from payment where provider = 'stripe' and provider_ref = $1",
        )
        .bind(reference)
        .scalar_one()
        .await?;
        let keys = keys_of(&self.0, entity, "stripe")
            .await?
            .ok_or_else(|| failed("entità non collegata"))?;
        let session: Value =
            client::get(format!("{}/checkout/sessions/{reference}", base(&self.0)))
                .basic_auth(&keys.secret, "")
                .ensure_successful()
                .await
                .and_then(|r| r.json())
                .map_err(failed)?;
        Ok(
            match (
                session["payment_status"].as_str(),
                session["status"].as_str(),
            ) {
                (Some("paid"), _) => Outcome::Succeeded {
                    fee_cents: match session["payment_intent"].as_str() {
                        Some(intent) => fee_of(&self.0, &keys, intent).await,
                        None => 0,
                    },
                },
                (_, Some("expired")) => Outcome::Cancelled,
                _ => Outcome::Pending,
            },
        )
    }
}

impl PaymentProvider for StripeProvider {
    fn name(&self) -> &'static str {
        "stripe"
    }

    fn status(&self, reference: String) -> OutcomeFuture {
        let provider = Self(self.0.clone());
        Box::pin(async move { provider.read(&reference).await.map_err(|e| e.to_string()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chiavi() {
        let k = keys_from("rk_test_abcdefgh1234").unwrap();
        assert_eq!(
            (k.environment.as_str(), k.client_id.as_str()),
            ("sandbox", "rk_test_…1234")
        );
        assert_eq!(
            keys_from("sk_live_abcdefgh1234").unwrap().environment,
            "live"
        );
        for bad in [
            "",
            "pk_live_abcdefgh1234",
            "sk_live",
            "whsec_abc",
            "rk_prova_x",
        ] {
            assert!(keys_from(bad).is_err(), "{bad}");
        }
    }
}

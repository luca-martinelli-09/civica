//! Stripe Connect (analisi M7). Ogni entità collega il suo account Stripe (Standard) con
//! l'onboarding di Stripe; `platform.stripe_account` lega l'account a ente ed entità e ricorda se
//! può incassare. Un pagamento online è una Checkout Session creata sull'account dell'entità
//! (addebito diretto), che Stripe fa scadere dopo 24 ore. Gli esiti arrivano a un solo webhook
//! della piattaforma: la firma si verifica sul corpo grezzo, l'ente si ricava dall'account
//! dell'evento e l'esito passa per lo stesso percorso idempotente del provider finto.

use crate::State;
use axum::Json;
use axum::body::Bytes;
use axum::extract::Path;
use axum::http::HeaderMap;
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::STRUCTURE_MANAGE;
use crate::providers::{Event, WebhookOutcome, apply_event};

const API: &str = "https://api.stripe.com/v1";
/// Una firma più vecchia di così si rifiuta, come fanno le librerie di Stripe.
const TOLERANCE_SECS: i64 = 300;

/// Chiavi della piattaforma (`STRIPE_SECRET_KEY`, `STRIPE_WEBHOOK_SECRET`); senza, Stripe è spento.
pub struct StripeConfig {
    pub secret_key: String,
    pub webhook_secret: String,
    /// Indirizzo dell'API (`STRIPE_API_BASE`, predefinito quello di Stripe): nei test un finto.
    pub api_base: String,
}

impl StripeConfig {
    pub fn from_env() -> Option<Self> {
        Some(Self {
            secret_key: std::env::var("STRIPE_SECRET_KEY").ok()?,
            webhook_secret: std::env::var("STRIPE_WEBHOOK_SECRET").ok()?,
            api_base: std::env::var("STRIPE_API_BASE").unwrap_or_else(|_| API.into()),
        })
    }
}

/// HMAC-SHA256 (RFC 2104) con `sha2`: per la sola firma dei webhook non serve un'altra libreria.
pub fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let pad = |b: u8| block.map(|x| x ^ b);
    let inner = Sha256::new()
        .chain_update(pad(0x36))
        .chain_update(message)
        .finalize();
    Sha256::new()
        .chain_update(pad(0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}

/// Verifica `Stripe-Signature: t=<secondi>,v1=<hex>` sul corpo grezzo, entro la tolleranza.
pub fn verify(header: &str, body: &[u8], secret: &str, now: i64) -> bool {
    let mut at = None;
    let mut signatures = vec![];
    for part in header.split(',') {
        match part.split_once('=') {
            Some(("t", v)) => at = v.parse::<i64>().ok(),
            Some(("v1", v)) => signatures.push(v),
            _ => {}
        }
    }
    let Some(at) = at.filter(|t| (now - t).abs() <= TOLERANCE_SECS) else {
        return false;
    };
    let mut signed = format!("{at}.").into_bytes();
    signed.extend_from_slice(body);
    let expected: String = hmac_sha256(secret.as_bytes(), &signed)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    // confronto a tempo costante
    signatures.iter().any(|s| {
        s.len() == expected.len()
            && s.bytes()
                .zip(expected.bytes())
                .fold(0, |acc, (a, b)| acc | (a ^ b))
                == 0
    })
}

async fn post(
    stripe: &StripeConfig,
    path: &str,
    account: Option<&str>,
    form: &[(&str, String)],
) -> Result<Value, AppError> {
    let mut request = reqwest::Client::new()
        .post(format!("{}{path}", stripe.api_base))
        .basic_auth(&stripe.secret_key, Some(""))
        .form(form);
    if let Some(account) = account {
        request = request.header("Stripe-Account", account);
    }
    let response = request
        .send()
        .await
        .map_err(|e| AppError::Internal(format!("Stripe: {e}")))?;
    let ok = response.status().is_success();
    let body: Value = response
        .json()
        .await
        .map_err(|e| AppError::Internal(format!("Stripe: {e}")))?;
    if !ok {
        let message = body["error"]["message"].as_str().unwrap_or("errore");
        return Err(AppError::PaymentInvalid(format!("Stripe: {message}")));
    }
    Ok(body)
}

/// La commissione di Stripe su un pagamento riuscito, dalla transazione di saldo del suo addebito
/// sull'account dell'entità. Se Stripe non risponde l'incasso vale lo stesso, senza commissione.
async fn fee_of(stripe: &StripeConfig, account: &str, payment_intent: &str) -> i64 {
    let fetched = async {
        reqwest::Client::new()
            .get(format!(
                "{}/payment_intents/{payment_intent}",
                stripe.api_base
            ))
            .query(&[("expand[]", "latest_charge.balance_transaction")])
            .basic_auth(&stripe.secret_key, Some(""))
            .header("Stripe-Account", account)
            .send()
            .await?
            .error_for_status()?
            .json::<Value>()
            .await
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

/// L'account Stripe dell'entità, se può già incassare.
pub(crate) async fn ready_account(
    conn: &mut PgConnection,
    tenant: Uuid,
    entity: Uuid,
) -> Result<String, AppError> {
    sqlx::query_scalar(
        "select account_id from platform.stripe_account
         where tenant_id = $1 and legal_entity_id = $2 and charges_enabled",
    )
    .bind(tenant)
    .bind(entity)
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| AppError::PaymentInvalid("l'entità non ha un account Stripe attivo".into()))
}

/// Scadenza più lontana di una Checkout Session: Stripe accetta da 30 minuti a 24 ore.
pub(crate) fn longest_expiry() -> DateTime<Utc> {
    Utc::now() + Duration::hours(23) + Duration::minutes(55)
}

/// Scadenza per pagare entro `by`: mai prima di 30 minuti, il minimo di Stripe.
pub(crate) fn expiry_by(by: DateTime<Utc>) -> DateTime<Utc> {
    by.max(Utc::now() + Duration::minutes(31))
}

/// Checkout Session sull'account dell'entità: (identificativo, pagina di pagamento).
pub(crate) async fn checkout_session(
    stripe: &StripeConfig,
    account: &str,
    tenant: Uuid,
    payment: Uuid,
    amount: i64,
    origin: &str,
    expires: DateTime<Utc>,
) -> Result<(String, String), AppError> {
    let session = post(
        stripe,
        "/checkout/sessions",
        Some(account),
        &[
            ("mode", "payment".into()),
            ("line_items[0][quantity]", "1".into()),
            ("line_items[0][price_data][currency]", "eur".into()),
            ("line_items[0][price_data][unit_amount]", amount.to_string()),
            (
                "line_items[0][price_data][product_data][name]",
                "Quote e rette".into(),
            ),
            ("success_url", format!("{origin}/")),
            ("cancel_url", format!("{origin}/")),
            ("expires_at", expires.timestamp().to_string()),
            ("client_reference_id", payment.to_string()),
            ("metadata[tenant_id]", tenant.to_string()),
            ("metadata[payment_id]", payment.to_string()),
        ],
    )
    .await?;
    let field = |name: &str| {
        session[name]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| AppError::Internal(format!("Stripe: sessione senza {name}")))
    };
    Ok((field("id")?, field("url")?))
}

/// Stripe come provider: lo stato di una Checkout Session sull'account dell'entità.
pub struct StripeProvider(pub std::sync::Arc<StripeConfig>);

impl crate::providers::PaymentProvider for StripeProvider {
    fn name(&self) -> &'static str {
        "stripe"
    }

    fn status(
        &self,
        reference: String,
        account: Option<String>,
    ) -> crate::providers::OutcomeFuture {
        use crate::providers::Outcome;
        let stripe = self.0.clone();
        Box::pin(async move {
            let account = account.ok_or("entità senza account Stripe")?;
            let session: Value = reqwest::Client::new()
                .get(format!("{}/checkout/sessions/{reference}", stripe.api_base))
                .basic_auth(&stripe.secret_key, Some(""))
                .header("Stripe-Account", &account)
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
                .map_err(|e| e.to_string())?
                .json()
                .await
                .map_err(|e| e.to_string())?;
            Ok(
                match (
                    session["payment_status"].as_str(),
                    session["status"].as_str(),
                ) {
                    (Some("paid"), _) => Outcome::Succeeded {
                        fee_cents: match session["payment_intent"].as_str() {
                            Some(intent) => fee_of(&stripe, &account, intent).await,
                            None => 0,
                        },
                    },
                    (_, Some("expired")) => Outcome::Cancelled,
                    _ => Outcome::Pending,
                },
            )
        })
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct StripeLink {
    /// Pagina di Stripe dove l'entità completa o aggiorna il suo account.
    pub url: String,
}

/// Collega l'entità a Stripe: crea l'account (Standard) la prima volta e restituisce il link
/// all'onboarding di Stripe. Permesso `structure.manage`.
#[utoipa::path(post, path = "/legal-entities/{id}/stripe-onboarding", tag = "money",
    params(("id" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = StripeLink), (status = 400, body = ErrorBody, description = "`payment.invalid`: Stripe non configurato"),
              (status = 404, body = ErrorBody)))]
pub async fn onboarding(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path(entity): Path<Uuid>,
) -> Result<Json<StripeLink>, AppError> {
    let stripe = state
        .stripe
        .as_deref()
        .ok_or_else(|| AppError::PaymentInvalid("Stripe non configurato".into()))?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let known: Option<Option<String>> = sqlx::query_scalar(
        "select (select account_id from platform.stripe_account s where s.tenant_id = e.tenant_id
                                                               and s.legal_entity_id = e.id)
         from legal_entity e where e.id = $1",
    )
    .bind(entity)
    .fetch_optional(&mut *tx)
    .await?;
    let account = match known.ok_or(AppError::NotFound)? {
        Some(account) => account,
        None => {
            let created = post(stripe, "/accounts", None, &[("type", "standard".into())]).await?;
            let account = created["id"].as_str().unwrap_or_default().to_owned();
            sqlx::query(
                "insert into platform.stripe_account (account_id, tenant_id, legal_entity_id) values ($1, $2, $3)",
            )
            .bind(&account)
            .bind(current.tenant.id)
            .bind(entity)
            .execute(&mut *tx)
            .await?;
            account
        }
    };
    // l'account resta registrato anche se il link non riesce: si riprova con lo stesso
    tx.commit().await?;
    let back = format!(
        "{}/impostazioni/organizzazione",
        crate::recovery::origin(&headers, state.secure_cookies)
    );
    let link = post(
        stripe,
        "/account_links",
        None,
        &[
            ("account", account),
            ("refresh_url", back.clone()),
            ("return_url", back),
            ("type", "account_onboarding".into()),
        ],
    )
    .await?;
    Ok(Json(StripeLink {
        url: link["url"].as_str().unwrap_or_default().into(),
    }))
}

/// Webhook di Stripe per tutti gli account collegati (eventi Connect): firma obbligatoria.
#[utoipa::path(post, path = "/webhooks/stripe", tag = "public",
    request_body(content = String, content_type = "application/json"),
    responses((status = 200, body = WebhookOutcome), (status = 400, body = ErrorBody, description = "`auth.token_invalid`: firma non valida"),
              (status = 404, body = ErrorBody, description = "Stripe non configurato")))]
pub async fn webhook(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<WebhookOutcome>, AppError> {
    let stripe = state.stripe.as_deref().ok_or(AppError::NotFound)?;
    let signature = headers
        .get("stripe-signature")
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    if !verify(
        signature,
        &body,
        &stripe.webhook_secret,
        Utc::now().timestamp(),
    ) {
        return Err(AppError::TokenInvalid);
    }
    let event: Value = serde_json::from_slice(&body).map_err(|_| AppError::TokenInvalid)?;
    let ignored = || {
        Ok(Json(WebhookOutcome {
            result: "ignored".into(),
        }))
    };
    let account = event["account"].as_str().unwrap_or_default();
    let object = &event["data"]["object"];
    if event["type"] == "account.updated" {
        sqlx::query(
            "update platform.stripe_account set charges_enabled = $2, updated_at = now() where account_id = $1",
        )
        .bind(account)
        .bind(object["charges_enabled"].as_bool().unwrap_or(false))
        .execute(&state.pool)
        .await?;
        return Ok(Json(WebhookOutcome {
            result: "applied".into(),
        }));
    }
    let kind = match (event["type"].as_str(), object["payment_status"].as_str()) {
        (Some("checkout.session.completed"), Some("paid"))
        | (Some("checkout.session.async_payment_succeeded"), _) => "payment.succeeded",
        (Some("checkout.session.async_payment_failed"), _) => "payment.failed",
        (Some("checkout.session.expired"), _) => "payment.cancelled",
        _ => return ignored(),
    };
    let Some(tenant) = crate::tenancy::by_stripe_account(&state.pool, account).await? else {
        return ignored();
    };
    let origin = crate::providers::site_origin(&tenant, &state.base_domain, state.secure_cookies);
    let result = apply_event(
        &state.pool,
        &tenant,
        &Event {
            provider: "stripe",
            event_id: event["id"].as_str().unwrap_or_default(),
            provider_ref: object["id"].as_str().unwrap_or_default(),
            kind,
            created_at: DateTime::from_timestamp(event["created"].as_i64().unwrap_or_default(), 0)
                .unwrap_or_else(Utc::now),
            fee_cents: match (kind, object["payment_intent"].as_str()) {
                ("payment.succeeded", Some(intent)) => fee_of(stripe, account, intent).await,
                _ => 0,
            },
        },
        &origin,
    )
    .await?;
    Ok(Json(WebhookOutcome {
        result: result.into(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_rfc_4231() {
        let mac = hmac_sha256(b"Jefe", b"what do ya want for nothing?");
        let hex: String = mac.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn firma_dei_webhook() {
        let body = br#"{"id":"evt_1"}"#;
        let sign = |at: i64, secret: &str| {
            let mut signed = format!("{at}.").into_bytes();
            signed.extend_from_slice(body);
            let hex: String = hmac_sha256(secret.as_bytes(), &signed)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            format!("t={at},v1={hex}")
        };
        assert!(verify(&sign(1000, "whsec"), body, "whsec", 1100));
        assert!(
            !verify(&sign(1000, "altro"), body, "whsec", 1100),
            "segreto sbagliato"
        );
        assert!(
            !verify(&sign(1000, "whsec"), body, "whsec", 2000),
            "troppo vecchia"
        );
        assert!(
            !verify(&sign(1000, "whsec"), b"{}", "whsec", 1100),
            "corpo cambiato"
        );
        assert!(!verify("t=1000", body, "whsec", 1000), "senza firma");
    }
}

//! Webhook dell'ente (analisi §19): istantanei sugli eventi di dominio o a tempo sull'orario delle
//! prenotazioni, con filtri; le consegne le prepara il database (migrazione `0010`) e le invia il
//! worker con la firma `Gestionale-Signature: t=<secondi>,v1=<hmac-sha256 di "t.corpo">`, i nuovi
//! tentativi della coda e il registro di ogni consegna. Gli indirizzi privati o locali non si
//! chiamano (SSRF), salvo `WEBHOOK_ALLOW_PRIVATE=1` in sviluppo.

use std::net::IpAddr;
use std::time::Instant;

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, new_token};
use crate::error::{AppError, ErrorBody};
use crate::permissions::WEBHOOK_MANAGE;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::WebhookInvalid(why.into())
}

/// Gli eventi che un webhook può ascoltare; `booking.time` è quello a tempo.
pub const CATALOG: &[&str] = &[
    "booking.time",
    "booking.created",
    "booking.updated",
    "booking.cancelled",
    "enrollment.created",
    "enrollment.status_changed",
    "payment.succeeded",
    "person.created",
];

/// Un indirizzo che un webhook può chiamare: niente rete locale, privata o di servizio.
/// L'IPv4 dentro un IPv6 di traduzione: NAT64 (`64:ff9b::/96`) e 6to4 (`2002::/16`).
fn embedded_v4(v6: std::net::Ipv6Addr) -> Option<std::net::Ipv4Addr> {
    let s = v6.segments();
    let v4 = |hi: u16, lo: u16| std::net::Ipv4Addr::from((u32::from(hi) << 16) | u32::from(lo));
    match s {
        [0x64, 0xff9b, 0, 0, 0, 0, hi, lo] => Some(v4(hi, lo)),
        [0x2002, hi, lo, ..] => Some(v4(hi, lo)),
        _ => None,
    }
}

fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            !(v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_multicast()
                || v4.is_documentation()
                || v4.octets()[0] == 100 && (64..128).contains(&v4.octets()[1])
                || v4.octets()[0] == 0)
        }
        IpAddr::V6(v6) => {
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (v6.segments()[0] & 0xfe00) == 0xfc00
                || (v6.segments()[0] & 0xffc0) == 0xfe80
                || v6
                    .to_ipv4_mapped()
                    .is_some_and(|v4| !is_public(IpAddr::V4(v4)))
                || embedded_v4(v6).is_some_and(|v4| !is_public(IpAddr::V4(v4))))
        }
    }
}

/// Controlla l'indirizzo prima di chiamarlo: tutti gli IP del nome devono essere pubblici.
pub(crate) async fn check_target(url: &str) -> Result<(), String> {
    resolve_public(url).await.map(|_| ())
}

/// Il nome dell'indirizzo e i suoi IP, tutti pubblici (vuoto se gli indirizzi privati sono
/// ammessi). Chi chiama si collega a questi IP: risolvendo di nuovo, un DNS che cambia risposta
/// fra il controllo e la chiamata manderebbe la richiesta a un indirizzo interno.
async fn resolve_public(url: &str) -> Result<(String, Vec<std::net::SocketAddr>), String> {
    let parsed = reqwest::Url::parse(url).map_err(|e| format!("indirizzo non valido: {e}"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("solo http e https".into());
    }
    let host = parsed.host_str().ok_or("indirizzo senza host")?.to_owned();
    if std::env::var("WEBHOOK_ALLOW_PRIVATE").is_ok_and(|v| v == "1") {
        return Ok((host, vec![]));
    }
    let port = parsed.port_or_known_default().unwrap_or(443);
    let addrs: Vec<_> = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|e| format!("host irraggiungibile: {e}"))?
        .collect();
    if addrs.is_empty() || addrs.iter().any(|a| !is_public(a.ip())) {
        return Err("indirizzo privato o locale: non si chiama".into());
    }
    Ok((host, addrs))
}

/// La firma di un corpo: `t=<secondi>,v1=<hex>`.
pub fn sign(secret: &str, at: i64, body: &[u8]) -> String {
    let mut signed = format!("{at}.").into_bytes();
    signed.extend_from_slice(body);
    let mac: String = crate::stripe::hmac_sha256(secret.as_bytes(), &signed)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("t={at},v1={mac}")
}

/// Il job del worker: invia una consegna se è ancora quella in programma.
pub async fn run_job(
    pool: &PgPool,
    tenant: Uuid,
    payload: &Value,
    attempt: i32,
    max_attempts: i32,
) -> Result<(), String> {
    let delivery: Uuid = payload["delivery_id"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .ok_or("delivery_id mancante")?;
    let mut tx = crate::tenancy::begin(pool, tenant)
        .await
        .map_err(|e| e.to_string())?;
    type Row = (
        String,
        DateTime<Utc>,
        Value,
        String,
        String,
        String,
        i32,
        String,
    );
    let row: Option<Row> = sqlx::query_as(
        "select d.status, d.scheduled_at, d.payload, d.event_type, s.url, s.secret, s.max_delay_minutes, d.event_key
         from webhook_delivery d join webhook_subscription s on s.tenant_id = d.tenant_id and s.id = d.subscription_id
         where d.id = $1 and s.active",
    )
    .bind(delivery)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    let Some((status, scheduled, data, event_type, url, secret, max_delay, key)) = row else {
        return Ok(()); // webhook disattivato o tolto
    };
    // riprogrammata: questo job è di un orario vecchio
    let planned: Option<DateTime<Utc>> = payload["scheduled_at"]
        .as_str()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|d| d.with_timezone(&Utc));
    if status != "pending" || planned.is_some_and(|p| p != scheduled) {
        return Ok(());
    }
    if Utc::now() - scheduled > chrono::Duration::minutes(max_delay.into()) {
        sqlx::query("update webhook_delivery set status = 'skipped', error = 'troppo in ritardo' where id = $1")
            .bind(delivery)
            .execute(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
        return tx.commit().await.map_err(|e| e.to_string());
    }
    tx.commit().await.map_err(|e| e.to_string())?;

    let body = serde_json::to_vec(&json!({
        "id": delivery, "type": event_type, "key": key, "scheduled_at": scheduled, "data": data,
    }))
    .map_err(|e| e.to_string())?;
    let started = Instant::now();
    let outcome = match resolve_public(&url).await.and_then(|(host, addrs)| {
        // ci si collega agli IP appena controllati, senza proxy di sistema
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .resolve_to_addrs(&host, &addrs)
            .build()
            .map_err(|e| e.to_string())
    }) {
        Err(e) => Err((None, e)),
        Ok(client) => client
            .post(&url)
            .header("content-type", "application/json")
            .header(
                "gestionale-signature",
                sign(&secret, Utc::now().timestamp(), &body),
            )
            .header("gestionale-delivery", delivery.to_string())
            .body(body)
            .send()
            .await
            .map_err(|e| (None, e.to_string()))
            .and_then(|r| {
                let code = r.status();
                if code.is_success() {
                    Ok(code.as_u16())
                } else {
                    Err((Some(code.as_u16()), format!("risposta {code}")))
                }
            }),
    };
    let duration = started.elapsed().as_millis() as i32;
    let (status, code, error) = match &outcome {
        Ok(code) => ("sent", Some(*code as i32), None),
        Err((code, e)) if attempt >= max_attempts => {
            ("failed", code.map(i32::from), Some(e.clone()))
        }
        Err((code, e)) => ("pending", code.map(i32::from), Some(e.clone())),
    };
    let mut tx = crate::tenancy::begin(pool, tenant)
        .await
        .map_err(|e| e.to_string())?;
    sqlx::query(
        "update webhook_delivery set status = $2, attempts = attempts + 1, response_code = $3, duration_ms = $4,
                error = $5, delivered_at = case when $2 = 'sent' then now() end
         where id = $1",
    )
    .bind(delivery)
    .bind(status)
    .bind(code)
    .bind(duration)
    .bind(&error)
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())?;
    outcome.map(|_| ()).map_err(|(_, e)| e)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct WebhookSubscription {
    pub id: Uuid,
    pub name: String,
    pub event_type: String,
    pub anchor: Option<String>,
    pub offset_minutes: i32,
    #[schema(value_type = Object)]
    pub filters: Value,
    pub url: String,
    pub max_delay_minutes: i32,
    pub active: bool,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct WebhookDelivery {
    pub id: Uuid,
    pub subscription_id: Uuid,
    pub subscription_name: String,
    pub event_type: String,
    pub scheduled_at: DateTime<Utc>,
    /// `pending`, `sent`, `failed`, `cancelled`, `skipped`.
    pub status: String,
    pub attempts: i32,
    pub response_code: Option<i32>,
    pub duration_ms: Option<i32>,
    pub error: Option<String>,
    pub delivered_at: Option<DateTime<Utc>>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Webhooks {
    pub subscriptions: Vec<WebhookSubscription>,
    pub deliveries: Vec<WebhookDelivery>,
    pub catalog: Vec<String>,
}

/// I webhook, le ultime consegne e il catalogo degli eventi. Permesso `webhook.manage`.
#[utoipa::path(get, path = "/webhooks", tag = "webhooks", security(("session" = [])),
    responses((status = 200, body = Webhooks)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Webhooks>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, WEBHOOK_MANAGE).await?;
    let subscriptions = sqlx::query_as(
        "select id, name, event_type, anchor, offset_minutes, filters, url, max_delay_minutes, active
         from webhook_subscription order by lower(name)",
    )
    .fetch_all(&mut *tx)
    .await?;
    let deliveries = sqlx::query_as(
        "select d.id, d.subscription_id, s.name as subscription_name, d.event_type, d.scheduled_at, d.status,
                d.attempts, d.response_code, d.duration_ms, d.error, d.delivered_at
         from webhook_delivery d join webhook_subscription s on s.tenant_id = d.tenant_id and s.id = d.subscription_id
         order by d.scheduled_at desc limit 50",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(Webhooks {
        subscriptions,
        deliveries,
        catalog: CATALOG.iter().map(|c| (*c).to_owned()).collect(),
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct WebhookInput {
    pub name: String,
    pub event_type: String,
    /// `start` o `end`, solo per `booking.time`.
    pub anchor: Option<String>,
    #[serde(default)]
    pub offset_minutes: i32,
    #[schema(value_type = Object)]
    #[serde(default = "empty")]
    pub filters: Value,
    pub url: String,
    #[serde(default = "an_hour")]
    pub max_delay_minutes: i32,
    #[serde(default = "yes")]
    pub active: bool,
}

fn empty() -> Value {
    json!({})
}
fn an_hour() -> i32 {
    60
}
fn yes() -> bool {
    true
}

fn check(w: &WebhookInput) -> Result<(), AppError> {
    if w.name.trim().is_empty() || !CATALOG.contains(&w.event_type.as_str()) {
        return Err(invalid("nome ed evento"));
    }
    if (w.event_type == "booking.time") != w.anchor.is_some()
        || w.anchor
            .as_deref()
            .is_some_and(|a| a != "start" && a != "end")
    {
        return Err(invalid("l'evento a tempo vuole inizio o fine"));
    }
    if !w.filters.is_object() || w.max_delay_minutes <= 0 {
        return Err(invalid("filtri e ritardo massimo"));
    }
    let url = reqwest::Url::parse(&w.url).map_err(|_| invalid("indirizzo"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(invalid("indirizzo http o https"));
    }
    Ok(())
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CreatedWebhook {
    pub id: Uuid,
    /// Il segreto per verificare la firma: si mostra solo ora.
    pub secret: String,
}

/// Un nuovo webhook, con il suo segreto di firma. Permesso `webhook.manage`.
#[utoipa::path(post, path = "/webhooks", tag = "webhooks", request_body = WebhookInput, security(("session" = [])),
    responses((status = 201, body = CreatedWebhook), (status = 400, body = ErrorBody)))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(w): Json<WebhookInput>,
) -> Result<(StatusCode, Json<CreatedWebhook>), AppError> {
    check(&w)?;
    check_target(&w.url).await.map_err(invalid)?;
    let secret = format!("whsec_{}", new_token());
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, WEBHOOK_MANAGE).await?;
    let id = sqlx::query_scalar(
        "insert into webhook_subscription (name, event_type, anchor, offset_minutes, filters, url, secret,
                                           max_delay_minutes, active, created_by_account_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) returning id",
    )
    .bind(w.name.trim())
    .bind(&w.event_type)
    .bind(&w.anchor)
    .bind(w.offset_minutes)
    .bind(&w.filters)
    .bind(&w.url)
    .bind(&secret)
    .bind(w.max_delay_minutes)
    .bind(w.active)
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(CreatedWebhook { id, secret })))
}

/// Modifica un webhook (il segreto resta). Permesso `webhook.manage`.
#[utoipa::path(put, path = "/webhooks/{id}", tag = "webhooks", params(("id" = Uuid, Path)),
    request_body = WebhookInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(w): Json<WebhookInput>,
) -> Result<StatusCode, AppError> {
    check(&w)?;
    check_target(&w.url).await.map_err(invalid)?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, WEBHOOK_MANAGE).await?;
    let done = sqlx::query(
        "update webhook_subscription set name = $2, event_type = $3, anchor = $4, offset_minutes = $5, filters = $6,
                url = $7, max_delay_minutes = $8, active = $9
         where id = $1",
    )
    .bind(id)
    .bind(w.name.trim())
    .bind(&w.event_type)
    .bind(&w.anchor)
    .bind(w.offset_minutes)
    .bind(&w.filters)
    .bind(&w.url)
    .bind(w.max_delay_minutes)
    .bind(w.active)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Una consegna di prova, subito. Permesso `webhook.manage`.
#[utoipa::path(post, path = "/webhooks/{id}/test", tag = "webhooks", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 201, body = crate::structure::Saved), (status = 404, body = ErrorBody)))]
pub async fn test(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, WEBHOOK_MANAGE).await?;
    let delivery: Uuid = sqlx::query_scalar(
        "insert into webhook_delivery (subscription_id, event_key, event_type, scheduled_at, payload)
         select id, 'test-' || uuidv7(), 'webhook.test', now(), jsonb_build_object('test', true)
         from webhook_subscription where id = $1
         returning id",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    sqlx::query("select webhook_enqueue(d) from webhook_delivery d where d.id = $1")
        .bind(delivery)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::structure::Saved { id: delivery }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indirizzi_privati_esclusi() {
        for private in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.1.10",
            "172.16.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "::1",
            "fd00::1",
            "fe80::1",
            "::ffff:127.0.0.1",
            "64:ff9b::a9fe:a9fe",
            "2002:7f00:1::1",
        ] {
            assert!(!is_public(private.parse().unwrap()), "{private}");
        }
        for public in ["93.184.216.34", "2606:2800:220:1:248:1893:25c8:1946"] {
            assert!(is_public(public.parse().unwrap()), "{public}");
        }
    }

    #[test]
    fn firma_verificabile() {
        let header = sign("whsec_x", 1_700_000_000, b"{}");
        assert!(crate::stripe::verify(
            &header,
            b"{}",
            "whsec_x",
            1_700_000_000
        ));
        assert!(!crate::stripe::verify(
            &header,
            b"{ }",
            "whsec_x",
            1_700_000_000
        ));
    }
}

//! Webhook dell'ente (analisi §19): istantanei sugli eventi di dominio o a tempo sull'orario delle
//! prenotazioni, con filtri; le consegne le prepara il database (migrazione `0010`) e le invia il
//! worker con la firma `Gestionale-Signature: t=<secondi>,v1=<hmac-sha256 di "t.corpo">`, i nuovi
//! tentativi della coda e il registro di ogni consegna. Gli indirizzi privati o locali non si
//! chiamano (SSRF), salvo `WEBHOOK_ALLOW_PRIVATE=1` in sviluppo.

use crate::sql::Fetch as _;
use std::net::IpAddr;
use std::time::Instant;

use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{create, update};

use crate::auth::{CurrentAccount, new_token};
use crate::error::{AppError, ErrorBody};
use crate::models::{self, WebhookPolicy};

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
    let mac: String = crate::actions::stripe::hmac_sha256(secret.as_bytes(), &signed)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("t={at},v1={mac}")
}

/// Accoda come job di Laravel le consegne arrivate al loro orario (task ogni 5 secondi). Le crea
/// il database (eventi di dominio, prenotazioni a tempo) e segna l'ente in `platform.webhook_pending`.
pub async fn dispatch_due() -> laravel::Result<usize> {
    let tenants: Vec<Uuid> = db::table("platform.webhook_pending")
        .pluck("tenant_id")
        .await?;
    let mut queued = 0;
    for tenant in tenants {
        let one = crate::tenancy::run(tenant, async || -> laravel::Result<usize> {
            // SQL: `update … returning`: ogni consegna si accoda una volta sola, anche con due giri insieme
            let due: Vec<(Uuid, DateTime<Utc>)> = crate::sql::query(
                "update webhook_delivery set queued_at = now()
                 where status = 'pending' and queued_at is null and scheduled_at <= now() + interval '1 minute'
                 returning id, scheduled_at",
            )
            .all()
            .await?;
            for (delivery_id, scheduled_at) in &due {
                let at =
                    laravel::time::Timestamp::from_millisecond(scheduled_at.timestamp_millis())
                        .map_err(|e| laravel::Error::msg(e.to_string()))?;
                crate::jobs::DeliverWebhook {
                    tenant,
                    delivery_id: *delivery_id,
                    scheduled_at: *scheduled_at,
                }
                .dispatch()
                .delay(at)
                .await?;
            }
            // l'ente esce dall'elenco quando non ha più consegne da accodare, nemmeno future
            let waiting = db::table("webhook_delivery")
                .filter(col("status").eq("pending") & col("queued_at").is_null());
            db::table("platform.webhook_pending")
                .filter(db::raw!("tenant_id = app_tenant()") & !db::exists(waiting))
                .delete()
                .await?;
            Ok(due.len())
        });
        queued +=
            crate::tenancy::logged(tenant, "webhook da accodare", one.await.map_err(Into::into));
    }
    Ok(queued)
}

/// Il job `DeliverWebhook`: invia una consegna se è ancora quella in programma.
pub async fn deliver(
    tenant: Uuid,
    delivery: Uuid,
    planned: DateTime<Utc>,
    attempt: i32,
    max_attempts: i32,
) -> Result<(), String> {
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
    let due = crate::tenancy::run(tenant, async || -> laravel::Result<Option<Row>> {
        // SQL: la consegna col suo webhook attivo, date chrono confrontate con quelle del job
        let row: Option<Row> = crate::sql::query(
            "select d.status, d.scheduled_at, d.payload, d.event_type, s.url, s.secret, s.max_delay_minutes, d.event_key
             from webhook_delivery d join webhook_subscription s on s.tenant_id = d.tenant_id and s.id = d.subscription_id
             where d.id = $1 and s.active",
        )
        .bind(delivery)
        .optional()
        .await?;
        // webhook disattivato o tolto
        let Some(row) = row else { return Ok(None) };
        // riprogrammata: questo job è di un orario vecchio
        if row.0 != "pending" || row.1 != planned {
            return Ok(None);
        }
        if Utc::now() - row.1 > chrono::Duration::minutes(row.6.into()) {
            update!(models::WebhookDelivery::query().filter(models::WebhookDelivery::id.eq(delivery)) {
                status: "skipped",
                error: "troppo in ritardo",
            })
            .await?;
            return Ok(None);
        }
        Ok(Some(row))
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some((_, scheduled, data, event_type, url, secret, _, key)) = due else {
        return Ok(());
    };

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
    crate::tenancy::run(tenant, async || {
        // i tentativi si contano nella stessa istruzione; l'ora della consegna è del database
        models::WebhookDelivery::query()
            .filter(models::WebhookDelivery::id.eq(delivery))
            .update_values(values! {
                status: status,
                attempts: col("attempts") + 1,
                response_code: code,
                duration_ms: duration,
                error: &error,
                delivered_at: db::raw!("case when {status} = 'sent' then now() end"),
            })
            .await
    })
    .await
    .map_err(|e| e.to_string())?;
    outcome.map(|_| ()).map_err(|(_, e)| e)
}

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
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
pub async fn list(current: CurrentAccount) -> Result<Json<Webhooks>, AppError> {
    current.authorize(WebhookPolicy::manage, ()).await?;
    let subscriptions = db::table("webhook_subscription")
        .select([
            "id",
            "name",
            "event_type",
            "anchor",
            "offset_minutes",
            "filters",
            "url",
            "max_delay_minutes",
            "active",
        ])
        .order_by(db::raw!("lower(name)"))
        .get()
        .await?;
    // SQL: il nome del webhook da un'altra tabella, date del contratto
    let deliveries = crate::sql::query(
        "select d.id, d.subscription_id, s.name as subscription_name, d.event_type, d.scheduled_at, d.status,
                d.attempts, d.response_code, d.duration_ms, d.error, d.delivered_at
         from webhook_delivery d join webhook_subscription s on s.tenant_id = d.tenant_id and s.id = d.subscription_id
         order by d.scheduled_at desc limit 50",
    ).all()
    .await?;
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
    current: CurrentAccount,
    Json(w): Json<WebhookInput>,
) -> Result<(StatusCode, Json<CreatedWebhook>), AppError> {
    check(&w)?;
    check_target(&w.url).await.map_err(invalid)?;
    let secret = format!("whsec_{}", new_token());
    current.authorize(WebhookPolicy::manage, ()).await?;
    let id = create!(models::WebhookSubscription {
        name: w.name.trim(),
        event_type: &w.event_type,
        anchor: w.anchor.clone(),
        offset_minutes: w.offset_minutes,
        filters: w.filters.clone(),
        url: &w.url,
        secret: &secret,
        max_delay_minutes: w.max_delay_minutes,
        active: w.active,
        created_by_account_id: current.id,
    })
    .await?
    .id;
    Ok((StatusCode::CREATED, Json(CreatedWebhook { id, secret })))
}

/// Modifica un webhook (il segreto resta). Permesso `webhook.manage`.
#[utoipa::path(put, path = "/webhooks/{webhook}", tag = "webhooks", params(("webhook" = Uuid, Path)),
    request_body = WebhookInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(w): Json<WebhookInput>,
) -> Result<StatusCode, AppError> {
    check(&w)?;
    check_target(&w.url).await.map_err(invalid)?;
    current.authorize(WebhookPolicy::manage, ()).await?;
    let this = models::WebhookSubscription::query().filter(models::WebhookSubscription::id.eq(id));
    let done = update!(this {
        name: w.name.trim(),
        event_type: &w.event_type,
        anchor: w.anchor.clone(),
        offset_minutes: w.offset_minutes,
        filters: w.filters.clone(),
        url: &w.url,
        max_delay_minutes: w.max_delay_minutes,
        active: w.active,
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Una consegna di prova, subito. Permesso `webhook.manage`.
#[utoipa::path(post, path = "/webhooks/{webhook}/test", tag = "webhooks", params(("webhook" = Uuid, Path)),
    security(("session" = [])), responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 404, body = ErrorBody)))]
pub async fn test(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    current.authorize(WebhookPolicy::manage, ()).await?;
    // SQL: `insert … select` con la chiave e l'ora del database
    let delivery: Uuid = crate::sql::query(
        "insert into webhook_delivery (subscription_id, event_key, event_type, scheduled_at, payload)
         select id, 'test-' || uuidv7(), 'webhook.test', now(), jsonb_build_object('test', true)
         from webhook_subscription where id = $1
         returning id",
    )
    .bind(id).scalar_optional()
    .await?
    .ok_or(AppError::NotFound)?;
    // SQL: la funzione del database che segna l'ente da accodare
    crate::sql::query("select webhook_enqueue(d) from webhook_delivery d where d.id = $1")
        .bind(delivery)
        .exec()
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id: delivery }),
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
        assert!(crate::actions::stripe::verify(
            &header,
            b"{}",
            "whsec_x",
            1_700_000_000
        ));
        assert!(!crate::actions::stripe::verify(
            &header,
            b"{ }",
            "whsec_x",
            1_700_000_000
        ));
    }
}

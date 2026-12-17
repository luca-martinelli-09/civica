//! Webhook dell'ente (analisi §19): istantanei sugli eventi di dominio o a tempo sull'orario delle
//! prenotazioni, con filtri; le consegne le prepara il database (migrazione `0010`) e le invia il
//! worker con la firma `Gestionale-Signature: t=<secondi>,v1=<hmac-sha256 di "t.corpo">`, i nuovi
//! tentativi della coda e il registro di ogni consegna. Gli indirizzi privati o locali non si
//! chiamano (SSRF), salvo `WEBHOOK_ALLOW_PRIVATE=1` in sviluppo.
use crate::sql::Fetch as _;
use std::net::IpAddr;
use std::time::Instant;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use uuid::Uuid;

use laravel::db::{self, col, values};
use laravel::model::update;

use crate::models;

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
    let port = parsed.port_or_known_default().unwrap_or(443);
    let addrs = public_addrs(&host, port).await?;
    Ok((host, addrs))
}

/// Gli IP di un host scritto dall'ente (webhook, server di posta), tutti pubblici; vuoto se gli
/// indirizzi privati sono ammessi.
pub(crate) async fn public_addrs(
    host: &str,
    port: u16,
) -> Result<Vec<std::net::SocketAddr>, String> {
    if laravel::resolve::<crate::AppState>()
        .await
        .is_ok_and(|s| s.webhook_allow_private)
    {
        return Ok(vec![]);
    }
    let addrs: Vec<_> = tokio::net::lookup_host((host, port))
        .await
        .map_err(|e| format!("host irraggiungibile: {e}"))?
        .collect();
    if addrs.is_empty() || addrs.iter().any(|a| !is_public(a.ip())) {
        return Err("indirizzo privato o locale: non si chiama".into());
    }
    Ok(addrs)
}

/// La firma di un corpo: `t=<secondi>,v1=<hex>`.
pub fn sign(secret: &str, at: i64, body: &[u8]) -> String {
    let mut signed = format!("{at}.").into_bytes();
    signed.extend_from_slice(body);
    let mac: String = crate::crypto::hmac_sha256(secret.as_bytes(), &signed)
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
                 returning id, scheduled_at at time zone 'UTC'",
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
            "select d.status, d.scheduled_at at time zone 'UTC', d.payload, d.event_type, s.url, s.secret, s.max_delay_minutes, d.event_key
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
        if crate::support::time::now_utc() - row.1 > chrono::Duration::minutes(row.6.into()) {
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
        // ci si collega agli IP appena controllati, senza proxy di sistema: per questo un client
        // per consegna (gli indirizzi sono fissati nel client) e non quello condiviso di Laravel
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .connect_timeout(std::time::Duration::from_secs(5))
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
                sign(&secret, crate::support::time::now_utc().timestamp(), &body),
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
    fn firma_di_istante_e_corpo() {
        let header = sign("whsec_x", 1_700_000_000, b"{}");
        assert!(header.starts_with("t=1700000000,v1="), "{header}");
        assert_ne!(header, sign("whsec_x", 1_700_000_000, b"{ }"));
        assert_ne!(header, sign("whsec_y", 1_700_000_000, b"{}"));
    }
}

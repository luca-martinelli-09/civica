//! Webhook: le luci si accendono 5 minuti prima di una prenotazione, la consegna si riprogramma se
//! l'orario cambia (il job vecchio non parte), la cancellazione la ferma; ogni chiamata è firmata.

use app::sql::Fetch as _;
use std::sync::{Arc, Mutex};

use crate::common::{login, setup};
use crate::offers::{call, ok, person, structure};
use app::models::{Booking, WebhookDelivery};
use app::support::time::to_utc;
use app::tenancy;
use laravel::db::values;
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};
use serde_json::{Value, json};

type Received = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

/// Un server che fa da centralina delle luci: risponde 200 e ricorda firma e corpo.
async fn lights() -> (String, Received) {
    let received: Received = Arc::default();
    let store = received.clone();
    let app = axum::Router::new().route(
        "/luci",
        axum::routing::post(
            move |headers: axum::http::HeaderMap, body: axum::body::Bytes| {
                let store = store.clone();
                async move {
                    let sig = headers["gestionale-signature"].to_str().unwrap().to_owned();
                    store.lock().unwrap().push((sig, body.to_vec()));
                    "ok"
                }
            },
        ),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}/luci"), received)
}

#[laravel::test]
async fn luci_cinque_minuti_prima_e_riprogrammate(app: laravel::Application) {
    // SAFETY: solo i test dei webhook leggono la variabile, e la impostano allo stesso valore
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let space = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/spaces",
        Some(json!({"section_id": unit, "code": "palestra",
        "name": "Palestra"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let who = person(&ctx, &c, "Pino", "1990-01-01").await;
    let (url, received) = lights().await;

    let bad = call(
        &ctx,
        &c,
        "POST",
        "/api/webhooks",
        Some(json!({"name": "x", "event_type": "booking.time",
        "url": url})),
    )
    .await;
    assert_eq!(bad.status, 400, "l'evento a tempo vuole inizio o fine");
    let hook = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/webhooks",
        Some(json!({"name": "Luci palestra",
        "event_type": "booking.time", "anchor": "start", "offset_minutes": -5,
        "filters": {"space_id": space}, "url": url})),
    )
    .await);
    let secret = hook["secret"].as_str().unwrap().to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/webhooks",
        Some(json!({"name": "Avvisa le cancellazioni",
        "event_type": "booking.cancelled", "url": url})),
    )
    .await);

    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    // salvato in chiaro prima della cifratura: firma lo stesso, e alla prima consegna si cifra
    app::tenancy::run(tenant, async || {
        app::sql::query(
            "update webhook_subscription set secret = $1 where event_type = 'booking.time'",
        )
        .bind(&secret)
        .exec()
        .await
    })
    .await
    .unwrap();
    let book = |minutes: i64| {
        let (space, who) = (space.clone(), who.clone());
        async move {
            let starts = Timestamp::now() + minutes.minutes();
            tenancy::run(tenant, async || {
                let booking = create!(Booking {
                    space_id: space.parse::<uuid::Uuid>().unwrap(),
                    person_id: who.parse::<uuid::Uuid>().unwrap(),
                    starts_at: starts,
                    ends_at: starts + 60.minutes(),
                    status: "confirmed",
                })
                .await?;
                Ok::<_, laravel::Error>(booking.id)
            })
            .await
            .unwrap()
        }
    };
    let soon = book(3).await; // 5 minuti prima è già passato da 2: parte subito
    let later = book(120).await;
    // il task che accoda le consegne in scadenza, poi i job accodati eseguiti qui
    let drain = || async {
        app::actions::webhooks::dispatch_due().await.unwrap();
        let queued = tenancy::run(tenant, async || {
            WebhookDelivery::query()
                .filter(WebhookDelivery::status.eq("pending"))
                .filter(WebhookDelivery::queued_at.is_not_null())
                .get()
                .await
        })
        .await
        .unwrap();
        for delivery in queued {
            let planned = to_utc(delivery.scheduled_at);
            let _ = app::actions::webhooks::deliver(tenant, delivery.id, planned, 1, 5).await;
        }
    };
    drain().await;
    let sent: Vec<Value> = received
        .lock()
        .unwrap()
        .iter()
        .map(|(_, b)| serde_json::from_slice(b).unwrap())
        .collect();
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["type"], "booking.time");
    assert_eq!(sent[0]["data"]["id"], soon.to_string());
    let (sig, body) = received.lock().unwrap()[0].clone();
    let at: i64 = sig[2..sig.find(',').unwrap()].parse().unwrap();
    assert!((chrono::Utc::now().timestamp() - at).abs() < 300);
    assert_eq!(sig, app::actions::webhooks::sign(&secret, at, &body));
    let kept: String = app::tenancy::run(tenant, async || {
        app::sql::query("select secret from webhook_subscription where event_type = 'booking.time'")
            .scalar_one()
            .await
    })
    .await
    .unwrap();
    assert!(kept.starts_with("enc:"), "{kept}");

    // la prenotazione di più tardi si sposta fra 4 minuti: consegna riprogrammata, parte subito
    tenancy::run(tenant, async || {
        let starts = Timestamp::now() + 4.minutes();
        Booking::query()
            .filter(Booking::id.eq(later))
            .update_values(values! { starts_at: starts, ends_at: starts + 60.minutes() })
            .await
    })
    .await
    .unwrap();
    drain().await;
    assert_eq!(received.lock().unwrap().len(), 2);
    // il job dell'orario vecchio, anche se arrivasse ora, non manda nulla
    let delivery = tenancy::run(tenant, async || {
        Ok::<_, laravel::Error>(
            WebhookDelivery::query()
                .filter(WebhookDelivery::event_key.eq(later.to_string()))
                .first_or_fail()
                .await?
                .id,
        )
    })
    .await
    .unwrap();
    let old = chrono::Utc::now() + chrono::Duration::minutes(115);
    app::actions::webhooks::deliver(tenant, delivery, old, 1, 5)
        .await
        .unwrap();
    assert_eq!(received.lock().unwrap().len(), 2);

    // una prenotazione cancellata: niente luci, ma l'avviso istantaneo della cancellazione
    let gone = book(90).await;
    tenancy::run(tenant, async || {
        Booking::query()
            .filter(Booking::id.eq(gone))
            .update_values(values! { status: "cancelled" })
            .await
    })
    .await
    .unwrap();
    drain().await;
    let all: Vec<Value> = received
        .lock()
        .unwrap()
        .iter()
        .map(|(_, b)| serde_json::from_slice(b).unwrap())
        .collect();
    assert_eq!(all.len(), 3);
    assert_eq!(all[2]["type"], "booking.cancelled");
    let log = ok(call(&ctx, &c, "GET", "/api/webhooks", None).await);
    let statuses: Vec<&str> = log["deliveries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["status"].as_str().unwrap())
        .collect();
    assert!(
        statuses.contains(&"cancelled") && statuses.iter().filter(|s| **s == "sent").count() == 3,
        "{statuses:?}"
    );
}

#[laravel::test]
async fn tag_e_tipologia_nelle_prenotazioni_e_nei_webhook(app: laravel::Application) {
    // SAFETY: solo i test dei webhook leggono la variabile, e la impostano allo stesso valore
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let space = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/spaces",
        Some(json!({"section_id": unit, "code": "museo", "name": "Museo"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let every_day: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["09:00", "12:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let path = format!("/api/spaces/{space}/booking-settings");
    let mut settings = json!({"status": "published", "kind": "astronave", "opening_hours": every_day,
        "description": "Il museo civico", "location": "Piazza Grande 1", "tags": [" Cultura ", "cultura", "visite"],
        "booking_rules": {"payment_methods": ["on_site"]}});
    assert_eq!(
        call(&ctx, &c, "PUT", &path, Some(settings.clone()))
            .await
            .body["error"]["code"],
        "space.invalid",
        "tipologia sconosciuta"
    );
    settings["kind"] = json!("museum");
    let r = call(&ctx, &c, "PUT", &path, Some(settings)).await;
    assert_eq!(r.status, 204, "{}", r.body);
    let saved = ok(call(&ctx, &c, "GET", &path, None).await);
    assert_eq!(
        (
            saved["kind"].as_str(),
            saved["tags"].clone(),
            saved["location"].as_str()
        ),
        (
            Some("museum"),
            json!(["cultura", "visite"]),
            Some("Piazza Grande 1")
        )
    );
    let spaces = ok(call(&ctx, &c, "GET", "/api/spaces", None).await);
    let row = spaces
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == space.as_str())
        .unwrap();
    assert_eq!(
        (row["kind"].as_str(), row["booking_status"].as_str()),
        (Some("museum"), Some("published"))
    );

    // il webhook delle prenotazioni del museo, filtrato sul tag dello spazio
    let (url, _) = lights().await;
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/webhooks",
        Some(json!({"name": "Museo", "event_type": "booking.created",
        "filters": {"space_tags": ["cultura"]}, "url": url})),
    )
    .await);
    let who = person(&ctx, &c, "Lia", "1990-01-01").await;
    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    let made = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(
            json!({"space_id": space, "person_id": who, "starts_at": slots[0]["starts_at"],
                    "payment_method": "on_site"}),
        ),
    )
    .await);
    let id = made["id"].as_str().unwrap().to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/bookings/{id}"),
        Some(json!({"party_size": 1, "tags": ["Scuola", "scuola"]})),
    )
    .await);
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let payload: Value = tenancy::run(tenant, async || {
        Ok::<_, laravel::Error>(
            WebhookDelivery::query()
                .filter(WebhookDelivery::event_type.eq("booking.created"))
                .order_by(WebhookDelivery::scheduled_at)
                .first_or_fail()
                .await?
                .payload,
        )
    })
    .await
    .unwrap();
    assert_eq!(
        (
            payload["space_kind"].as_str(),
            payload["space_tags"].clone(),
            payload["space_code"].as_str()
        ),
        (Some("museum"), json!(["cultura", "visite"]), Some("museo"))
    );

    // l'elenco si filtra per tipologia e per tag, della prenotazione o dello spazio
    let list = |q: &str| {
        let (ctx, c) = (&ctx, c.clone());
        let q = format!(
            "/api/bookings?from={}T00:00:00Z&to={}T00:00:00Z{q}",
            tomorrow - chrono::Duration::days(1),
            tomorrow + chrono::Duration::days(1)
        );
        async move {
            ok(call(ctx, &c, "GET", &q, None).await)
                .as_array()
                .unwrap()
                .len()
        }
    };
    assert_eq!(list("&kind=museum").await, 1);
    assert_eq!(list("&kind=event").await, 0);
    assert_eq!(list("&tag=scuola").await, 1);
    assert_eq!(list("&tag=Visite").await, 1, "il tag dello spazio");
    assert_eq!(list("&tag=sport").await, 0);
    let one = ok(call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/bookings?from={}T00:00:00Z&to={}T00:00:00Z",
            tomorrow,
            tomorrow + chrono::Duration::days(1)
        ),
        None,
    )
    .await);
    assert_eq!(one[0]["tags"], json!(["scuola"]));
}

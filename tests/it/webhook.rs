//! Webhook: le luci si accendono 5 minuti prima di una prenotazione, la consegna si riprogramma se
//! l'orario cambia (il job vecchio non parte), la cancellazione la ferma; ogni chiamata è firmata.

use std::sync::{Arc, Mutex};

use crate::common::{login, setup};
use crate::offerte::{call, ok, person, structure};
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
    unsafe { std::env::set_var("WEBHOOK_ALLOW_PRIVATE", "1") };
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

    let tenant: uuid::Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let book = |minutes: i64| {
        let (ctx, space, who) = (&ctx, space.clone(), who.clone());
        async move {
            let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
            let id: uuid::Uuid = sqlx::query_scalar(
                "insert into booking (space_id, person_id, starts_at, ends_at, status)
                 values ($1::uuid, $2::uuid, now() + make_interval(mins => $3), now() + make_interval(mins => $3 + 60), 'confirmed')
                 returning id",
            )
            .bind(space)
            .bind(who)
            .bind(minutes as i32)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
            tx.commit().await.unwrap();
            id
        }
    };
    let soon = book(3).await; // 5 minuti prima è già passato da 2: parte subito
    let later = book(120).await;
    // il task che accoda le consegne in scadenza, poi i job accodati eseguiti qui
    let drain = || async {
        app::actions::webhooks::dispatch_due().await.unwrap();
        let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
        let queued: Vec<(uuid::Uuid, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
            "select id, scheduled_at at time zone 'UTC' from webhook_delivery where status = 'pending' and queued_at is not null",
        )
        .fetch_all(&mut *tx)
        .await
        .unwrap();
        drop(tx);
        for (delivery, planned) in queued {
            let _ = app::actions::webhooks::deliver(tenant, delivery, planned, 1, 5).await;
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
    assert!(app::actions::stripe::verify(
        &sig,
        &body,
        &secret,
        chrono::Utc::now().timestamp()
    ));

    // la prenotazione di più tardi si sposta fra 4 minuti: consegna riprogrammata, parte subito
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    sqlx::query("update booking set starts_at = now() + interval '4 minutes', ends_at = now() + interval '64 minutes' where id = $1")
        .bind(later)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    drain().await;
    assert_eq!(received.lock().unwrap().len(), 2);
    // il job dell'orario vecchio, anche se arrivasse ora, non manda nulla
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    let delivery: uuid::Uuid =
        sqlx::query_scalar("select id from webhook_delivery where event_key = $1")
            .bind(later.to_string())
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    drop(tx);
    let old = chrono::Utc::now() + chrono::Duration::minutes(115);
    app::actions::webhooks::deliver(tenant, delivery, old, 1, 5)
        .await
        .unwrap();
    assert_eq!(received.lock().unwrap().len(), 2);

    // una prenotazione cancellata: niente luci, ma l'avviso istantaneo della cancellazione
    let gone = book(90).await;
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    sqlx::query("update booking set status = 'cancelled' where id = $1")
        .bind(gone)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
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
    unsafe { std::env::set_var("WEBHOOK_ALLOW_PRIVATE", "1") };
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
    let tenant: uuid::Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    let payload: Value = sqlx::query_scalar(
        "select payload from webhook_delivery where event_type = 'booking.created' order by scheduled_at limit 1",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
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

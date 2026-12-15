//! Metodi di pagamento: accesi per entità, ristretti per spazio e offerta, mostrati solo se pronti;
//! PayPal con un finto in locale (`common::fake_paypal`).

use crate::common::{Ctx, login, send, setup};
use crate::offerte::{call, ok, structure};
use app::actions::payment_methods::of_installments;
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};

const IBAN: &str = "IT60X0542811101000000123456";

async fn admin(ctx: &Ctx) -> String {
    login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap()
}

async fn tenant_id(ctx: &Ctx) -> uuid::Uuid {
    sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap()
}

/// L'entità dell'unità.
async fn entity_of(ctx: &Ctx, c: &str, unit: &str) -> String {
    let s = ok(call(ctx, c, "GET", "/api/structure", None).await);
    s["units"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["id"] == unit)
        .unwrap()["legal_entity_id"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn set(ctx: &Ctx, c: &str, entity: &str, enabled: Value, iban: Option<&str>) -> u16 {
    let path = format!("/api/legal-entities/{entity}/payment-methods");
    let body =
        json!({"enabled": enabled, "iban": iban, "instructions": "Scrivici per altri modi."});
    call(ctx, c, "PUT", &path, Some(body)).await.status.as_u16()
}

async fn connect(ctx: &Ctx, c: &str, entity: &str, secret: Option<&str>) -> u16 {
    let path = format!("/api/legal-entities/{entity}/paypal");
    let body = json!({"environment": "sandbox", "client_id": "client-di-prova", "secret": secret});
    call(ctx, c, "PUT", &path, Some(body)).await.status.as_u16()
}

async fn stripe(ctx: &Ctx, c: &str, entity: &str, secret: &str) -> u16 {
    let path = format!("/api/legal-entities/{entity}/stripe");
    let body = json!({"secret": secret});
    call(ctx, c, "PUT", &path, Some(body)).await.status.as_u16()
}

/// Uno spazio pubblico a 5 € a persona con i metodi dati; restituisce id, codice e inizio.
async fn space(ctx: &Ctx, c: &str, unit: &str, code: &str, methods: Value) -> (String, Value) {
    let space = ok(call(
        ctx,
        c,
        "POST",
        "/api/spaces",
        Some(json!({"section_id": unit, "code": code, "name": code})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let hours: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["09:00", "12:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let r = call(
        ctx,
        c,
        "PUT",
        &format!("/api/spaces/{space}/booking-settings"),
        Some(
            json!({"status": "published", "access": "public", "opening_hours": hours, "shared_capacity": 50,
            "booking_rules": {"slot_minutes": 180, "payment_methods": methods},
            "rates": [{"code": "posto", "label": "Posto", "pricing_mode": "per_person", "amount_cents": 500}]}),
        ),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let day = tenancy::today_offline() + chrono::Duration::days(2);
    let slots = ok(call(
        ctx,
        c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={day}"),
        None,
    )
    .await);
    (space, slots[0]["starts_at"].clone())
}

/// I metodi dello spazio come li vede chi non ha un accesso.
async fn shown(ctx: &Ctx, space: &str) -> Value {
    let all = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/public/bookable-spaces",
        None,
        None,
    )
    .await;
    all.body
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == space)
        .unwrap()["payment_methods"]
        .clone()
}

async fn book(ctx: &Ctx, (space, at): &(String, Value), email: &str, method: &str) -> (u16, Value) {
    let r = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/public/bookings",
        None,
        Some(
            json!({"space_id": space, "starts_at": at, "first_name": "Ugo", "last_name": "Verdi",
            "email": email, "payment_method": method}),
        ),
    )
    .await;
    (r.status.as_u16(), r.body)
}

async fn start(ctx: &Ctx, code: &Value, method: &str) -> (u16, Value) {
    let r = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/public/booking-payments",
        None,
        Some(json!({"code": code, "method": method})),
    )
    .await;
    (r.status.as_u16(), r.body)
}

async fn managed(ctx: &Ctx, b: &Value) -> Value {
    let path = format!(
        "/api/public/bookings/{}?f={}",
        b["code"].as_str().unwrap(),
        b["signature"].as_str().unwrap()
    );
    send(&ctx.app, "GET", &ctx.a, &path, None, None).await.body
}

/// (stato, metodo, commissione) dell'incasso con quel riferimento.
async fn payment(ctx: &Ctx, reference: &Value) -> (String, String, i64) {
    let reference = reference.as_str().unwrap().to_owned();
    tenancy::run(tenant_id(ctx).await, async || {
        sql::query("select status, method, fee_cents from payment where provider_ref = $1")
            .bind(&reference)
            .one::<(String, String, i64)>()
            .await
    })
    .await
    .unwrap()
}

#[laravel::test]
async fn metodi_per_entita_e_spazio(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let (unit, _) = structure(&ctx, &c).await;
    let entity = entity_of(&ctx, &c, &unit).await;
    let free = space(&ctx, &c, &unit, "libero", json!([])).await;
    // di serie: la carta di prova e i contanti; carta e PayPal sono accesi ma non collegati
    assert_eq!(shown(&ctx, &free.0).await, json!(["card_test", "cash"]));

    // il bonifico vuole l'IBAN
    let all = json!(["card", "paypal", "card_test", "bank_transfer", "cash"]);
    assert_eq!(set(&ctx, &c, &entity, all.clone(), None).await, 400);
    assert_eq!(
        set(&ctx, &c, &entity, all.clone(), Some("IT00X")).await,
        400
    );
    assert_eq!(
        set(&ctx, &c, &entity, json!(["assegno"]), Some(IBAN)).await,
        400
    );
    assert_eq!(set(&ctx, &c, &entity, all.clone(), Some(IBAN)).await, 204);

    // PayPal: le chiavi si provano prima di salvarle e il secret non si rilegge
    assert_eq!(connect(&ctx, &c, &entity, None).await, 400);
    assert_eq!(connect(&ctx, &c, &entity, Some("sbagliato")).await, 400);
    assert_eq!(connect(&ctx, &c, &entity, Some("secret-buono")).await, 204);
    assert_eq!(
        connect(&ctx, &c, &entity, None).await,
        204,
        "resta quello di prima"
    );
    let list = ok(call(&ctx, &c, "GET", "/api/payment-methods", None).await);
    let mine = list
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["legal_entity_id"] == entity.as_str())
        .unwrap();
    assert_eq!(
        mine["paypal"],
        json!({"environment": "sandbox", "client_id": "client-di-prova"})
    );
    let leaked: i64 = tenancy::run(tenant_id(&ctx).await, async || {
        sql::query(
            "select (select count(*) from audit_log where after::text like '%secret-buono%')
                  + (select count(*) from payment_provider_account where position('secret-buono'::bytea in secret_enc) > 0)",
        )
        .scalar_one()
        .await
    })
    .await
    .unwrap();
    assert_eq!(leaked, 0, "il secret è cifrato, anche nel registro");

    // Stripe: la chiave della singola entità, provata e mai riletta
    assert_eq!(stripe(&ctx, &c, &entity, "pk_test_buona").await, 400);
    assert_eq!(stripe(&ctx, &c, &entity, "rk_test_sbagliata").await, 400);
    assert_eq!(stripe(&ctx, &c, &entity, "rk_test_buona").await, 204);
    let list = ok(call(&ctx, &c, "GET", "/api/payment-methods", None).await);
    assert!(!list.to_string().contains("rk_test_buona"), "{list}");
    assert!(
        list.to_string()
            .contains(r#""stripe":{"environment":"sandbox","key":"rk_test_…uona"}"#),
        "{list}"
    );

    assert_eq!(shown(&ctx, &free.0).await, all, "tutti insieme");
    // lo spazio ne tiene alcuni; i nomi di prima valgono ancora
    let some = space(&ctx, &c, &unit, "alcuni", json!(["cash", "paypal"])).await;
    assert_eq!(shown(&ctx, &some.0).await, json!(["paypal", "cash"]));
    let old = space(&ctx, &c, &unit, "vecchio", json!(["online"])).await;
    assert_eq!(
        shown(&ctx, &old.0).await,
        json!(["card", "paypal", "card_test"])
    );
    assert_eq!(book(&ctx, &some, "a@example.org", "card").await.0, 400);
    assert_eq!(
        book(&ctx, &some, "a@example.org", "bank_transfer").await.0,
        400
    );
    assert_eq!(book(&ctx, &old, "a@example.org", "on_site").await.0, 400);

    // il bonifico: confermata, con IBAN e causale nella pagina della prenotazione
    let (status, b) = book(&ctx, &free, "ugo@example.org", "bank_transfer").await;
    assert_eq!((status, &b["status"]), (201, &json!("confirmed")), "{b}");
    let p = managed(&ctx, &b).await["payment"].clone();
    assert_eq!(
        (&p["iban"], &p["amount_cents"]),
        (&json!(IBAN), &json!(500))
    );
    assert!(
        p["reference"].as_str().unwrap().contains("Ugo Verdi"),
        "{p}"
    );

    // spento dall'entità, sparisce ovunque
    assert_eq!(
        set(&ctx, &c, &entity, json!(["cash"]), Some(IBAN)).await,
        204
    );
    assert_eq!(shown(&ctx, &free.0).await, json!(["cash"]));
    assert_eq!(shown(&ctx, &old.0).await, json!([]));
    assert_eq!(
        managed(&ctx, &b).await["payment"]["iban"],
        Value::Null,
        "l'IBAN si vede solo col bonifico acceso"
    );
}

#[laravel::test]
async fn paypal_incassa_al_ritorno_o_dal_controllo(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let (unit, _) = structure(&ctx, &c).await;
    let entity = entity_of(&ctx, &c, &unit).await;
    assert_eq!(connect(&ctx, &c, &entity, Some("secret-buono")).await, 204);
    let s = space(&ctx, &c, &unit, "gita", json!(["paypal"])).await;

    let (_, b) = book(&ctx, &s, "ugo@example.org", "paypal").await;
    assert_eq!(b["status"], "held", "{b}");
    assert_eq!(start(&ctx, &b["code"], "card").await.0, 400, "non ammessa");
    let (status, checkout) = start(&ctx, &b["code"], "paypal").await;
    assert_eq!(status, 201, "{checkout}");
    let order = checkout["provider_ref"].as_str().unwrap().to_owned();
    assert_eq!(
        checkout["checkout_url"],
        format!("https://paypal.test/{order}")
    );
    let path = format!("/api/legal-entities/{entity}/paypal");
    assert_eq!(
        call(&ctx, &c, "DELETE", &path, None).await.status,
        400,
        "con un pagamento in corso non si scollega"
    );

    // il ritorno incassa, una volta sola, e riporta solo a una pagina di questo sito
    for _ in 0..2 {
        let r = send(
            &ctx.app,
            "GET",
            &ctx.a,
            &format!("/api/paypal/return?back=https://altro.example&token={order}&PayerID=X"),
            None,
            None,
        )
        .await;
        assert_eq!(r.status, 303, "{}", r.body);
        assert_eq!(
            payment(&ctx, &checkout["provider_ref"]).await,
            ("succeeded".into(), "paypal".into(), 87)
        );
    }
    let now = managed(&ctx, &b).await;
    assert_eq!(
        (&now["status"], &now["paid"], &now["payment"]),
        (&json!("confirmed"), &json!(true), &Value::Null)
    );

    // pagina chiusa prima del ritorno: ci pensa il controllo periodico; una prenotazione
    // annullata nel frattempo non si incassa
    let (_, kept) = book(&ctx, &s, "eva@example.org", "paypal").await;
    let (_, kept_pay) = start(&ctx, &kept["code"], "paypal").await;
    let (_, gone) = book(&ctx, &s, "ivo@example.org", "paypal").await;
    let (_, gone_pay) = start(&ctx, &gone["code"], "paypal").await;
    let cancel = format!(
        "/api/public/bookings/{}/cancel?f={}",
        gone["code"].as_str().unwrap(),
        gone["signature"].as_str().unwrap()
    );
    assert_eq!(
        send(&ctx.app, "POST", &ctx.a, &cancel, None, None)
            .await
            .status,
        200
    );
    let tenant = tenancy::by_id(tenant_id(&ctx).await)
        .await
        .unwrap()
        .unwrap();
    let state = laravel::resolve::<app::AppState>().await.unwrap();
    let provider = app::actions::paypal::PaypalProvider((*state).clone());
    for pay in [&kept_pay, &gone_pay] {
        let reference = pay["provider_ref"].as_str().unwrap();
        tenancy::run(tenant_id(&ctx).await, async || {
            app::actions::providers::settle(&tenant, &provider, reference, "http://x").await;
            Ok::<_, app::error::AppError>(())
        })
        .await
        .unwrap();
    }
    assert_eq!(
        payment(&ctx, &kept_pay["provider_ref"]).await.0,
        "succeeded"
    );
    assert_eq!(
        payment(&ctx, &gone_pay["provider_ref"]).await.0,
        "cancelled"
    );
}

#[laravel::test]
async fn stripe_incassa_al_ritorno_o_dal_controllo(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let (unit, _) = structure(&ctx, &c).await;
    let entity = entity_of(&ctx, &c, &unit).await;
    assert_eq!(stripe(&ctx, &c, &entity, "rk_test_buona").await, 204);
    let s = space(&ctx, &c, &unit, "gita", json!(["card"])).await;
    let state = laravel::resolve::<app::AppState>().await.unwrap();
    let pay = async |p: &Value| {
        let base = state.stripe_api_base.as_deref().unwrap();
        let id = p["provider_ref"].as_str().unwrap();
        laravel::http::client::post(format!("{base}/paga/{id}"))
            .ensure_successful()
            .await
            .unwrap();
    };
    let back = async |p: &Value| {
        let id = p["provider_ref"].as_str().unwrap();
        let path = format!("/api/stripe/return?back=/portale&session={id}");
        let r = send(&ctx.app, "GET", &ctx.a, &path, None, None).await;
        assert_eq!(r.status, 303, "{}", r.body);
    };

    let (_, b) = book(&ctx, &s, "ugo@example.org", "card").await;
    assert_eq!(start(&ctx, &b["code"], "card_test").await.0, 400);
    let (status, checkout) = start(&ctx, &b["code"], "card").await;
    assert_eq!(status, 201, "{checkout}");
    let reference = &checkout["provider_ref"];
    // tornare senza aver pagato non conferma niente
    back(&checkout).await;
    assert_eq!(payment(&ctx, reference).await.0, "pending");
    let path = format!("/api/legal-entities/{entity}/stripe");
    assert_eq!(call(&ctx, &c, "DELETE", &path, None).await.status, 400);
    pay(&checkout).await;
    for _ in 0..2 {
        back(&checkout).await;
        assert_eq!(
            payment(&ctx, reference).await,
            ("succeeded".into(), "card".into(), 87)
        );
    }
    assert_eq!(managed(&ctx, &b).await["status"], "confirmed");

    // chi ricomincia e poi paga nella prima scheda, chiudendola: i soldi sono arrivati, quindi il
    // controllo periodico registra anche l'incasso che qui risultava annullato
    let (_, b) = book(&ctx, &s, "eva@example.org", "card").await;
    let (_, first) = start(&ctx, &b["code"], "card").await;
    let (_, second) = start(&ctx, &b["code"], "card").await;
    assert_eq!(payment(&ctx, &first["provider_ref"]).await.0, "cancelled");
    pay(&first).await;
    tenancy::run(tenant_id(&ctx).await, async || {
        sql::query("update payment set created_at = created_at - interval '5 minutes'")
            .exec()
            .await
    })
    .await
    .unwrap();
    let providers = app::delivery::providers(&state);
    app::actions::providers::poll_pending(&providers, "localhost", false)
        .await
        .unwrap();
    assert_eq!(payment(&ctx, &first["provider_ref"]).await.0, "succeeded");
    assert_eq!(payment(&ctx, &second["provider_ref"]).await.0, "pending");
}

#[laravel::test]
async fn l_offerta_restringe_i_metodi(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let (unit, kind) = structure(&ctx, &c).await;
    let mut body = json!({"code": "gita", "name": "Gita", "offer_type_id": kind, "section_id": unit,
        "status": "published", "payment_methods": ["cash"]});
    let offer = ok(call(&ctx, &c, "POST", "/api/offers", Some(body.clone())).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(
            json!([{"code": "quota", "label": "Quota", "amount_cents": 1000,
            "revenue_nature": "specific_consideration"}]),
        ),
    )
    .await);
    let who = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ada", "last_name": "Neri", "birth_date": "1990-01-01"})),
    )
    .await)["id"]
        .clone();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": who})),
    )
    .await);
    let methods = async || {
        tenancy::run(tenant_id(&ctx).await, async || {
            let ids: Vec<uuid::Uuid> = sql::query("select id from installment")
                .scalar_all()
                .await?;
            of_installments(&ids).await.map(|o| o.methods)
        })
        .await
        .unwrap()
    };
    assert_eq!(methods().await, ["cash"]);
    body["payment_methods"] = json!([]);
    let path = format!("/api/offers/{offer}");
    assert_eq!(
        call(&ctx, &c, "PUT", &path, Some(body.clone()))
            .await
            .status,
        204
    );
    assert_eq!(
        methods().await,
        ["card_test", "cash"],
        "vuota: come l'entità"
    );
    body["payment_methods"] = json!(["assegno"]);
    assert_eq!(call(&ctx, &c, "PUT", &path, Some(body)).await.status, 400);
}

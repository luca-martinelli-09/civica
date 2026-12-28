//! Il pagamento nella pagina della prenotazione: il dovuto cambiato a mano (importo, sconto,
//! gratis) finché non c'è una ricevuta, il link del pagamento online per email, le note della
//! prenotazione e la riapertura che rimette in piedi l'addebito annullato.

use crate::common::{Ctx, login, setup};
use crate::offers::{call, ok, structure};
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};

/// Uno spazio con 10 posti a 5 € a persona, da pagare sul posto; restituisce (spazio, inizio).
async fn space(ctx: &Ctx, c: &str) -> (String, Value) {
    let (unit, _) = structure(ctx, c).await;
    let space = ok(call(
        ctx,
        c,
        "POST",
        "/api/spaces",
        Some(json!({"section_id": unit, "code": "gita", "name": "Gita"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mornings: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["09:00", "12:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let r = call(ctx, c, "PUT", &format!("/api/spaces/{space}/booking-settings"),
        Some(json!({"status": "published", "opening_hours": mornings, "shared_capacity": 10,
            "booking_rules": {"slot_minutes": 180, "payment_methods": ["on_site"]},
            "rates": [{"code": "posto", "label": "Posto", "pricing_mode": "per_person", "amount_cents": 500}]})))
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let tomorrow = tenancy::today_offline() + chrono::Duration::days(1);
    let at = ok(call(
        ctx,
        c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await)[0]["starts_at"]
        .clone();
    (space, at)
}

/// Una persona (con l'email, se c'è) e la sua prenotazione: (persona, prenotazione).
async fn book(
    ctx: &Ctx,
    c: &str,
    (space, at): &(String, Value),
    name: &str,
    email: Option<&str>,
) -> (String, Value) {
    let who = ok(call(
        ctx,
        c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": name, "last_name": "Rossi", "birth_date": "1990-01-01", "email": email})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let b = ok(call(
        ctx,
        c,
        "POST",
        "/api/bookings",
        Some(json!({"space_id": space, "person_id": who, "starts_at": at, "payment_method": "on_site"})),
    )
    .await);
    (who, b)
}

async fn get(ctx: &Ctx, c: &str, path: String) -> Value {
    ok(call(ctx, c, "GET", &path, None).await)
}

/// Cambia il dovuto dell'addebito: (stato, codice d'errore).
async fn amount(ctx: &Ctx, c: &str, charge: &Value, cents: i64, kind: &str) -> (u16, Value) {
    let r = call(
        ctx,
        c,
        "PUT",
        &format!("/api/charges/{}/amount", charge.as_str().unwrap()),
        Some(json!({"amount_cents": cents, "kind": kind, "reason": "Accordo con la segreteria"})),
    )
    .await;
    (r.status.as_u16(), r.body["error"]["code"].clone())
}

async fn pay(
    ctx: &Ctx,
    c: &str,
    who: &str,
    installment: &Value,
    cents: i64,
    receipt: bool,
) -> Value {
    let r = call(
        ctx,
        c,
        "POST",
        "/api/payments",
        Some(
            json!({"payer_person_id": who, "method": "cash", "amount_cents": cents,
                    "received_on": tenancy::today_offline(), "installment_ids": [installment],
                    "issue_receipt": receipt}),
        ),
    )
    .await;
    assert_eq!(r.status, 201, "{}", r.body);
    r.body["id"].clone()
}

async fn admin(ctx: &Ctx) -> String {
    login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap()
}

#[laravel::test]
async fn importo_sconto_e_gratis_finche_non_c_e_la_ricevuta(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let s = space(&ctx, &c).await;
    let (marta, b) = book(&ctx, &c, &s, "Marta", None).await;
    let id = b["id"].as_str().unwrap().to_owned();
    let charge = b["charge_id"].clone();
    let booking = || get(&ctx, &c, format!("/api/bookings/{id}"));

    assert_eq!(amount(&ctx, &c, &charge, 1500, "modification").await.0, 204);
    let now = booking().await;
    assert_eq!(
        (now["amount_cents"].as_i64(), now["due_cents"].as_i64()),
        (Some(1500), Some(1500))
    );
    assert_eq!(
        amount(&ctx, &c, &charge, 1600, "discount").await,
        (400, json!("payment.invalid")),
        "lo sconto abbassa"
    );
    assert_eq!(amount(&ctx, &c, &charge, 1200, "discount").await.0, 204);
    let charges = get(&ctx, &c, format!("/api/persons/{marta}/charges")).await;
    assert_eq!(
        (
            charges[0]["list_amount_cents"].as_i64(),
            charges[0]["adjustments_cents"].as_i64(),
            charges[0]["free"].as_bool()
        ),
        (Some(500), Some(700), Some(false))
    );

    // gratis: la prenotazione resta confermata, niente da pagare
    assert_eq!(
        amount(&ctx, &c, &charge, 100, "write_off").await.0,
        400,
        "gratis è zero"
    );
    assert_eq!(amount(&ctx, &c, &charge, 0, "write_off").await.0, 204);
    let free = booking().await;
    assert_eq!(
        (
            free["status"].as_str(),
            free["amount_cents"].as_i64(),
            free["due_cents"].as_i64(),
            free["paid"].as_bool()
        ),
        (Some("confirmed"), Some(0), Some(0), Some(true))
    );
    let charges = get(&ctx, &c, format!("/api/persons/{marta}/charges")).await;
    assert_eq!(charges[0]["free"], true);

    // di nuovo a pagamento: una rata nuova; pagata in parte con la ricevuta, non cambia più
    assert_eq!(amount(&ctx, &c, &charge, 800, "modification").await.0, 204);
    let due = booking().await;
    assert_eq!(due["due_cents"], 800);
    pay(&ctx, &c, &marta, &due["installment_id"], 300, true).await;
    assert_eq!(
        amount(&ctx, &c, &charge, 900, "modification").await,
        (409, json!("charge.documented"))
    );

    // senza ricevuta si cambia, ma non sotto il pagato
    let (ugo, other) = book(&ctx, &c, &s, "Ugo", None).await;
    let charge = other["charge_id"].clone();
    pay(&ctx, &c, &ugo, &other["installment_id"], 300, false).await;
    assert_eq!(
        amount(&ctx, &c, &charge, 200, "discount").await,
        (409, json!("charge.paid_beyond"))
    );
    assert_eq!(amount(&ctx, &c, &charge, 400, "discount").await.0, 204);
    let after = get(
        &ctx,
        &c,
        format!("/api/bookings/{}", other["id"].as_str().unwrap()),
    )
    .await;
    assert_eq!(after["due_cents"], 100);

    // il motivo resta nel registro della prenotazione, con la rettifica
    let log = get(
        &ctx,
        &c,
        format!("/api/bookings/{}/activity", other["id"].as_str().unwrap()),
    )
    .await;
    assert!(
        log.to_string().contains("Accordo con la segreteria"),
        "{log}"
    );
}

#[laravel::test]
async fn link_del_pagamento_per_email(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let s = space(&ctx, &c).await;
    let (marta, b) = book(&ctx, &c, &s, "Marta", Some("marta@example.org")).await;
    let start = |who: &str, installment: &Value| {
        json!({"payer_person_id": who, "installment_ids": [installment], "provider": "auto",
               "send_email": true})
    };
    let link = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments/online",
        Some(start(&marta, &b["installment_id"])),
    )
    .await);
    let tenant = ctx.tenant(&ctx.a).await;
    let sent: Vec<(String, Value, Option<String>)> = tenancy::run(tenant, async || {
        sql::query(
            "select recipient, payload, source_type from message where template = 'payment-link'",
        )
        .all()
        .await
    })
    .await
    .unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        (
            sent[0].0.as_str(),
            &sent[0].1["secret_link"],
            sent[0].2.as_deref()
        ),
        ("marta@example.org", &link["checkout_url"], Some("booking"))
    );
    assert_eq!(sent[0].1["amount"], "5,00 €");
    // nel registro delle email inviate, col tipo della notifica
    let page = get(&ctx, &c, "/api/sent-emails".into()).await;
    assert!(
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["template"] == "payment-link" && e["kind"] == "Link per pagare online"),
        "{page}"
    );

    // senza email non parte niente, nemmeno il pagamento
    let (ugo, other) = book(&ctx, &c, &s, "Ugo", None).await;
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/payments/online",
        Some(start(&ugo, &other["installment_id"])),
    )
    .await;
    assert_eq!(
        (r.status.as_u16(), r.body["error"]["code"].as_str()),
        (400, Some("person.without_email"))
    );
    let again = get(
        &ctx,
        &c,
        format!("/api/bookings/{}", other["id"].as_str().unwrap()),
    )
    .await;
    assert_eq!(again["due_cents"], 500, "nessun incasso in attesa");
}

/// Un operatore che vede le persone ma non le modifica.
pub(crate) async fn reader(ctx: &Ctx, admin: &str) -> String {
    let person = ok(call(
        ctx,
        admin,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Carla", "last_name": "Neri", "email": "carla@example.org"})),
    )
    .await);
    let account = ok(call(
        ctx,
        admin,
        "POST",
        "/api/accounts/invitations",
        Some(json!({"person_id": person["id"]})),
    )
    .await);
    let role = ok(call(
        ctx,
        admin,
        "POST",
        "/api/roles",
        Some(json!({"key": "lettura", "name": "Lettura", "permissions": ["person.read"]})),
    )
    .await);
    ok(call(
        ctx,
        admin,
        "POST",
        "/api/role-assignments",
        Some(json!({"account_id": account["account_id"], "role_id": role["id"]})),
    )
    .await);
    let id = account["account_id"].as_str().unwrap().parse().unwrap();
    crate::common::activate(ctx.tenant(&ctx.a).await, id, "password-di-carla").await;
    login(&ctx.app, &ctx.a, "carla@example.org", "password-di-carla")
        .await
        .session_cookie
        .unwrap()
}

#[laravel::test]
async fn note_della_prenotazione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let s = space(&ctx, &c).await;
    let (marta, b) = book(&ctx, &c, &s, "Marta", None).await;
    let path = format!("/api/bookings/{}/notes", b["id"].as_str().unwrap());
    let note = ok(call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(json!({"body": "Paga al bar", "visibility": "staff"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/notes/{note}"),
        Some(json!({"body": "Pagherà al bar sabato", "visibility": "staff", "pinned": true})),
    )
    .await;
    assert_eq!(r.status, 204);
    let list = get(&ctx, &c, path.clone()).await;
    assert_eq!(
        (list[0]["body"].as_str(), list[0]["pinned"].as_bool()),
        (Some("Pagherà al bar sabato"), Some(true))
    );
    // anche nella scheda di chi ha prenotato
    let person = get(&ctx, &c, format!("/api/parties/{marta}/notes")).await;
    assert_eq!(person[0]["id"], note.as_str());

    // chi vede le persone legge le note, non ne scrive
    let carla = reader(&ctx, &c).await;
    assert_eq!(
        get(&ctx, &carla, path.clone()).await[0]["id"],
        note.as_str()
    );
    let r = call(
        &ctx,
        &carla,
        "POST",
        &path,
        Some(json!({"body": "x", "visibility": "staff"})),
    )
    .await;
    assert_eq!(r.status, 403, "{}", r.body);
    let r = call(
        &ctx,
        &c,
        "GET",
        "/api/bookings/00000000-0000-0000-0000-000000000000/notes",
        None,
    )
    .await;
    assert_eq!(r.status, 404);

    let r = call(&ctx, &c, "DELETE", &format!("/api/notes/{note}"), None).await;
    assert_eq!(r.status, 204);
    assert_eq!(get(&ctx, &c, path).await, json!([]));
}

#[laravel::test]
async fn riaperta_riprende_l_addebito_se_non_e_rimborsato(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let s = space(&ctx, &c).await;
    let (ada, b) = book(&ctx, &c, &s, "Ada", None).await;
    let id = b["id"].as_str().unwrap().to_owned();
    let status = |to: &'static str| {
        let (ctx, c, path) = (&ctx, c.clone(), format!("/api/bookings/{id}/status"));
        async move {
            let r = call(ctx, &c, "POST", &path, Some(json!({"status": to}))).await;
            assert_eq!(r.status, 204, "{}", r.body);
        }
    };
    let booking = || get(&ctx, &c, format!("/api/bookings/{id}"));
    let charges = || get(&ctx, &c, format!("/api/persons/{ada}/charges"));
    // uno sconto, poi pagata e annullata: l'incasso resta libero
    assert_eq!(
        amount(&ctx, &c, &b["charge_id"], 400, "discount").await.0,
        204
    );
    let payment = pay(&ctx, &c, &ada, &b["installment_id"], 400, false).await;
    status("cancelled").await;
    assert_eq!(booking().await["amount_cents"], 400, "tiene il suo prezzo");
    // l'incasso resta fra quelli della prenotazione, da rimborsare
    let payments = || get(&ctx, &c, format!("/api/bookings/{id}/payments"));
    let freed = payments().await;
    assert_eq!(
        (&freed[0]["id"], freed[0]["available_cents"].as_i64()),
        (&payment, Some(400)),
        "{freed}"
    );

    // riaperta: lo stesso addebito, scontato, di nuovo da pagare
    status("confirmed").await;
    let back = booking().await;
    assert_eq!(
        (&back["charge_id"], back["due_cents"].as_i64()),
        (&b["charge_id"], Some(400))
    );
    assert_eq!(charges().await.as_array().unwrap().len(), 1);

    // annullata di nuovo e l'incasso rimborsato: riaprendo nasce un addebito nuovo
    status("cancelled").await;
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/payments/{}/refund", payment.as_str().unwrap()),
        Some(json!({"amount_cents": 400, "method": "cash", "reason": "Annullata"})),
    )
    .await;
    assert_eq!(r.status, 201, "{}", r.body);
    let refunded = payments().await;
    assert_eq!(refunded.as_array().unwrap().len(), 1, "una volta sola");
    assert_eq!(refunded[0]["available_cents"], 0);
    status("confirmed").await;
    let fresh = booking().await;
    assert_ne!(fresh["charge_id"], b["charge_id"]);
    assert_eq!(fresh["due_cents"], 500, "a prezzo pieno");
    assert_eq!(charges().await.as_array().unwrap().len(), 2);
}

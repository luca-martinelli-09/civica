//! Le prenotazioni nel portale: il dettaglio di una propria (con luogo, modulo, regole e la firma
//! del link per le azioni), quelle degli altri come se non esistessero, e l'annullo dal dettaglio
//! solo finché la regola dello spazio lo ammette.

use crate::common::{login, setup};
use crate::offerte::{call, ok, structure};
use app::tenancy;
use serde_json::{Value, json};

/// Il primo orario libero tra `days` giorni.
async fn slot(ctx: &crate::common::Ctx, c: &str, space: &str, days: i64) -> Value {
    let day = tenancy::today_offline() + chrono::Duration::days(days);
    ok(call(
        ctx,
        c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={day}"),
        None,
    )
    .await)[0]["starts_at"]
        .clone()
}

#[laravel::test]
async fn dettaglio_proprio_altrui_404_e_annullo_con_la_regola(app: laravel::Application) {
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
        Some(json!({"section_id": unit, "code": "campo", "name": "Campo"})),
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
    let r = call(&ctx, &c, "PUT", &format!("/api/spaces/{space}/booking-settings"),
        Some(json!({"status": "published", "opening_hours": mornings, "location": "Via dello Sport 1, Sona",
            "booking_rules": {"slot_minutes": 180, "cancel_hours": 48, "payment_methods": ["on_site"]},
            "form": {"attendees": false, "fields": [{"key": "squadra", "label": "Squadra", "type": "text", "required": false}]},
            "rates": [{"code": "turno", "label": "Turno", "pricing_mode": "per_slot", "amount_cents": 2000}]})))
    .await;
    assert_eq!(r.status, 204, "{}", r.body);

    let mom = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(
            json!({"first_name": "Marta", "last_name": "Bianchi", "birth_date": "1985-02-01",
                    "email": "marta@example.org"}),
        ),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let other = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ugo", "last_name": "Verdi", "birth_date": "1980-01-01"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let m = crate::portale::account_for(&ctx, &c, &mom, "marta@example.org").await;

    // Marta prenota dal portale fra cinque giorni, con la risposta al modulo
    let later = slot(&ctx, &c, &space, 5).await;
    let mine = ok(call(
        &ctx,
        &m,
        "POST",
        "/api/bookings",
        Some(
            json!({"space_id": space, "person_id": mom, "starts_at": later,
                    "payment_method": "on_site", "answers": {"squadra": "Leoni"}}),
        ),
    )
    .await);
    let id = mine["id"].as_str().unwrap();
    let d = ok(call(&ctx, &m, "GET", &format!("/api/portal/bookings/{id}"), None).await);
    assert_eq!(d["booking"]["person_id"], mom.as_str());
    assert_eq!(d["booking"]["answers"]["squadra"], "Leoni");
    assert_eq!(d["booking"]["amount_cents"], 2000);
    assert_eq!(d["booking"]["due_cents"], 2000);
    assert_eq!(d["location"], "Via dello Sport 1, Sona");
    assert_eq!(d["space_code"], "campo");
    assert_eq!(d["form"]["fields"][0]["label"], "Squadra");
    assert_eq!(d["pay_online"], false);
    assert_eq!(d["manage"]["can_cancel"], true, "{d}");
    assert_eq!(d["manage"]["code"], d["booking"]["code"]);

    // una prenotazione di un altro: per Marta non esiste, anche dalla lista
    let theirs = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(json!({"space_id": space, "person_id": other, "starts_at": slot(&ctx, &c, &space, 6).await,
                    "payment_method": "on_site"})),
    )
    .await);
    let r = call(
        &ctx,
        &m,
        "GET",
        &format!("/api/portal/bookings/{}", theirs["id"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(r.status, 404, "{}", r.body);
    let r = call(
        &ctx,
        &m,
        "GET",
        &format!("/api/portal/bookings/{}", uuid::Uuid::new_v4()),
        None,
    )
    .await;
    assert_eq!(r.status, 404, "{}", r.body);

    // le letture di tutta la famiglia: solo i suoi dati, come quelle di una persona
    let today = tenancy::today_offline();
    let range = format!(
        "from={today}T00:00:00Z&to={}T00:00:00Z",
        today + chrono::Duration::days(30)
    );
    let all = ok(call(
        &ctx,
        &m,
        "GET",
        &format!("/api/portal/bookings?{range}"),
        None,
    )
    .await);
    assert_eq!(all.as_array().unwrap().len(), 1, "{all}");
    assert_eq!(all[0]["id"], id);
    let people = ok(call(&ctx, &m, "GET", "/api/portal/people", None).await);
    let one = ok(call(&ctx, &m, "GET", &format!("/api/portal/people/{mom}"), None).await);
    assert_eq!(people, json!([one]));
    let docs = ok(call(&ctx, &m, "GET", "/api/portal/documents", None).await);
    assert_eq!(docs["people"].as_array().unwrap().len(), 1, "{docs}");
    assert_eq!(docs["people"][0]["person_id"], mom.as_str());
    let lessons = ok(call(
        &ctx,
        &m,
        "GET",
        &format!("/api/portal/lessons?{range}"),
        None,
    )
    .await);
    assert_eq!(lessons, json!([{"person_id": mom, "lessons": []}]));

    // la segreteria incassa: il pagamento si vede nel dettaglio, anche dopo l'annullo
    let money = ok(call(&ctx, &m, "GET", &format!("/api/portal/people/{mom}"), None).await);
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(
            json!({"payer_person_id": mom, "method": "cash", "amount_cents": 2000,
                    "received_on": app::tenancy::today_offline(),
                    "installment_ids": [money["charges"][0]["installments"][0]["id"]]}),
        ),
    )
    .await;
    assert_eq!(r.status, 201, "{}", r.body);

    // annulla col link firmato del dettaglio: l'addebito si chiude, il dettaglio lo dice
    let signed = |action: &str| {
        format!(
            "/api/public/bookings/{}/{action}?f={}",
            d["booking"]["code"].as_str().unwrap(),
            d["signature"].as_str().unwrap()
        )
    };
    let done = ok(call(&ctx, &m, "POST", &signed("cancel"), None).await);
    assert_eq!(done["status"], "cancelled");
    let d = ok(call(&ctx, &m, "GET", &format!("/api/portal/bookings/{id}"), None).await);
    assert_eq!(d["booking"]["status"], "cancelled");
    assert_eq!(d["booking"]["due_cents"], 0);
    assert_eq!(d["manage"]["can_cancel"], false);
    assert_eq!(d["payments"][0]["id"], r.body["id"], "{d}");
    assert_eq!(d["payments"][0]["amount_cents"], 2000);
    let r = call(&ctx, &m, "POST", &signed("cancel"), None).await;
    assert_eq!(r.status, 400, "{}", r.body);

    // domani è dentro le 48 ore: non si annulla più online, e il dettaglio lo dice prima
    let soon = slot(&ctx, &c, &space, 1).await;
    let near = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(json!({"space_id": space, "person_id": mom, "starts_at": soon, "payment_method": "on_site"})),
    )
    .await);
    let d = ok(call(
        &ctx,
        &m,
        "GET",
        &format!("/api/portal/bookings/{}", near["id"].as_str().unwrap()),
        None,
    )
    .await);
    assert_eq!(d["manage"]["can_cancel"], false, "{d}");
    let r = call(
        &ctx,
        &m,
        "POST",
        &format!(
            "/api/public/bookings/{}/cancel?f={}",
            d["booking"]["code"].as_str().unwrap(),
            d["signature"].as_str().unwrap()
        ),
        None,
    )
    .await;
    assert_eq!(r.status, 400, "{}", r.body);
    assert_eq!(r.body["error"]["code"], "space.invalid");
}

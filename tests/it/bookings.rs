//! Prenotazioni: due persone che prenotano lo stesso orario nello stesso momento hanno una sola
//! conferma; la tariffa segue la fascia; la prenotazione si conferma col pagamento, decade se non
//! si paga in tempo e, annullata, libera lo spazio.

use crate::common::{login, send, setup};
use crate::offers::{call, ok, person, structure};
use app::models::{Booking, Payment};
use app::sql::{self, Fetch as _};
use app::tenancy;
use laravel::db::{self, values};
use serde_json::{Value, json};

#[laravel::test]
async fn stesso_orario_nello_stesso_momento_una_sola_conferma(app: laravel::Application) {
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
        Some(json!({"section_id": unit, "code": "padel-1",
        "name": "Campo padel 1"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let every_day: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["08:00", "22:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let r = call(&ctx, &c, "PUT", &format!("/api/spaces/{space}/booking-settings"), Some(json!({
        "status": "published", "party_min": 2, "party_max": 4, "opening_hours": every_day,
        "booking_rules": {"slot_minutes": 90, "hold_minutes": 10},
        "rates": [{"code": "sera", "label": "Sera", "pricing_mode": "per_slot", "amount_cents": 5000, "from_time": "18:00:00"},
                  {"code": "giorno", "label": "Giorno", "pricing_mode": "per_slot", "amount_cents": 4000}]}))).await;
    assert_eq!(r.status, 204, "{}", r.body);

    let yaml =
        String::from_utf8(call(&ctx, &c, "GET", "/api/config/export", None).await.raw).unwrap();
    assert!(
        yaml.contains("booking_status: published") && yaml.contains("code: sera"),
        "le tariffe viaggiano con lo spazio"
    );

    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    let slots = slots.as_array().unwrap();
    assert_eq!(
        slots.len(),
        9,
        "dalle 8 alle 21:30, un'ora e mezza alla volta"
    );
    assert_eq!(
        (
            slots[0]["amount_cents"].as_i64(),
            slots[8]["amount_cents"].as_i64()
        ),
        (Some(4000), Some(5000))
    );
    let evening = slots[8]["starts_at"].as_str().unwrap().to_owned();

    let (ada, bea) = (
        person(&ctx, &c, "Ada", "1990-01-01").await,
        person(&ctx, &c, "Bea", "1990-01-01").await,
    );
    let too_many = call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(json!({"space_id": space, "person_id": ada,
        "starts_at": evening, "party_size": 5})),
    )
    .await;
    assert_eq!(too_many.body["error"]["code"], "space.invalid");

    // insieme, su compiti distinti: decide il vincolo del database
    let mut set = tokio::task::JoinSet::new();
    for who in [&ada, &bea] {
        let (app, slug, c) = (ctx.app.clone(), ctx.a.clone(), c.clone());
        let body =
            json!({"space_id": space, "person_id": who, "starts_at": evening, "party_size": 4});
        set.spawn(
            async move { send(&app, "POST", &slug, "/api/bookings", Some(&c), Some(body)).await },
        );
    }
    let outcomes = set.join_all().await;
    let won: Vec<&crate::common::Resp> = outcomes.iter().filter(|r| r.status == 201).collect();
    assert_eq!(won.len(), 1, "una sola conferma");
    assert!(
        outcomes
            .iter()
            .any(|r| r.body["error"]["code"] == "space.busy")
    );
    let booking = won[0].body.clone();
    assert_eq!(
        (booking["status"].as_str(), booking["amount_cents"].as_i64()),
        (Some("held"), Some(5000))
    );
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    assert_eq!(slots[8]["free"], false);

    // la palestra intera con una metà occupata non è libera, e non si prenota
    let half = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/spaces",
        Some(json!({"section_id": unit, "code": "padel-1-a",
        "name": "Metà", "parent_space_id": space})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let noon = slots[3]["starts_at"].as_str().unwrap().to_owned();
    let noon_end = slots[3]["ends_at"].as_str().unwrap().to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/spaces/{half}/closures"),
        Some(json!({"starts_at": noon, "ends_at": noon_end,
        "reason": "Manutenzione"})),
    )
    .await);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    assert_eq!(slots[3]["free"], false, "una metà è chiusa");
    let busy = call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(json!({"space_id": space, "person_id": ada,
        "starts_at": noon, "party_size": 2})),
    )
    .await;
    assert_eq!(busy.body["error"]["code"], "space.busy");

    // pagata, si conferma
    ok(call(&ctx, &c, "POST", "/api/payments", Some(json!({"payer_person_id": booking["person_id"], "method": "cash",
        "amount_cents": 5000, "received_on": app::tenancy::today_offline(), "installment_ids": [booking["installment_id"]]}))).await);
    let listed = ok(call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/bookings?from={tomorrow}T00:00:00Z&to={}T00:00:00Z&space_id={space}",
            tomorrow + chrono::Duration::days(1)
        ),
        None,
    )
    .await);
    assert_eq!(
        (listed[0]["status"].as_str(), listed[0]["paid"].as_bool()),
        (Some("confirmed"), Some(true))
    );

    // la pagina della prenotazione: la segreteria la legge, un altro ente e chi non c'entra no
    let path = format!("/api/bookings/{}", booking["id"].as_str().unwrap());
    let one = ok(call(&ctx, &c, "GET", &path, None).await);
    assert_eq!(
        (one["id"].as_str(), one["status"].as_str()),
        (booking["id"].as_str(), Some("confirmed"))
    );
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let elsewhere = send(&ctx.app, "GET", &ctx.b, &path, Some(&bruno), None).await;
    assert_eq!(elsewhere.status, 404, "di un altro ente");
    let cora = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Cora", "last_name": "Rete",
        "birth_date": "1990-01-01", "email": "cora.rete@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let cora = crate::portal::account_for(&ctx, &c, &cora, "cora.rete@example.org").await;
    let stranger = send(&ctx.app, "GET", &ctx.a, &path, Some(&cora), None).await;
    assert_eq!(stranger.status, 404, "non è sua né di un figlio");

    // un'altra trattenuta non pagata in tempo decade e libera l'orario
    let morning = slots[0]["starts_at"].as_str().unwrap().to_owned();
    let held = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(json!({"space_id": space, "person_id": bea,
        "starts_at": morning, "party_size": 2})),
    )
    .await);
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        Booking::query()
            .filter(Booking::id.eq(held["id"].as_str().unwrap().parse::<uuid::Uuid>().unwrap()))
            .update_values(values! { hold_expires_at: db::raw!("now() - interval '1 minute'") })
            .await
    })
    .await
    .unwrap();
    // il giro vale per tutti gli enti e altri test lo chiamano insieme: conta l'orario libero
    app::actions::bookings::expire_holds().await.unwrap();
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    assert_eq!(
        slots[0]["free"], true,
        "la trattenuta scaduta libera l'orario"
    );

    // la segreteria annulla quella pagata: lo spazio torna libero e i 50 € restano liberi sull'incasso
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!(
            "/api/bookings/{}/cancellation",
            booking["id"].as_str().unwrap()
        ),
        Some(json!({"reason": "Pioggia"})),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    assert_eq!(slots[8]["free"], true);
    let payer = booking["person_id"].as_str().unwrap();
    let payments = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{payer}/payments"),
        None,
    )
    .await);
    assert_eq!(
        payments[0]["available_cents"], 5000,
        "da rimborsare o mettere a credito"
    );
}

#[laravel::test]
async fn partita_a_quattro_in_quattro_quote(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let entity = ok(call(&ctx, &c, "GET", "/api/units", None).await)[0]["legal_entity_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let space = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/spaces",
        Some(json!({"section_id": unit, "code": "padel-2",
        "name": "Campo padel 2"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let every_day: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["08:00", "22:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    ok(call(&ctx, &c, "PUT", &format!("/api/spaces/{space}/booking-settings"), Some(json!({
        "status": "published", "party_min": 2, "party_max": 4, "opening_hours": every_day,
        "rates": [{"code": "ora", "label": "Ora", "pricing_mode": "per_slot", "amount_cents": 4000}]}))).await);

    // quattro soci con la tessera
    let socio = ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "rollover_day": "10-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": "board_resolution"}))).await)["id"].as_str().unwrap().to_owned();
    let today = app::tenancy::today_offline();
    let mut players = vec![];
    for (first, last) in [
        ("Ada", "Rossi"),
        ("Bea", "Verdi"),
        ("Cia", "Bianchi"),
        ("Dino", "Neri"),
    ] {
        let p = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/persons",
            Some(json!({"first_name": first, "last_name": last,
            "birth_date": "1990-01-01", "email": format!("{}@example.org", first.to_lowercase())})),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        ok(call(&ctx, &c, "POST", "/api/memberships", Some(json!({"legal_entity_id": entity, "party_id": p,
            "membership_type_id": socio, "category": "ordinario", "admitted_on": today, "admission_ref": "Delibera 1/2026"}))).await);
        players.push((p, 0, last));
    }
    let book = ok(call(&ctx, &c, "GET", "/api/memberships", None).await);
    for player in players.iter_mut() {
        player.1 = book
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["person_id"] == player.0.as_str())
            .unwrap()["member_number"]
            .as_i64()
            .unwrap();
    }
    let stranger = person(&ctx, &c, "Ugo", "1990-01-01").await;

    // Ada prenota dal portale e indica gli altri col numero di tessera
    let ada = crate::portal::account_for(&ctx, &c, &players[0].0, "ada@example.org").await;
    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    let starts = slots[2]["starts_at"].clone();
    let numbers: Vec<Value> = players[1..]
        .iter()
        .map(|(_, n, last)| json!({"member_number": n, "last_name": last}))
        .collect();
    let as_ada = |body: Value| {
        let (ctx, ada) = (&ctx, ada.clone());
        async move {
            send(
                &ctx.app,
                "POST",
                &ctx.a,
                "/api/bookings",
                Some(&ada),
                Some(body),
            )
            .await
        }
    };
    let not_mine = as_ada(
        json!({"space_id": space, "person_id": players[0].0, "starts_at": starts,
        "participants": [{"person_id": stranger}], "split": true}),
    )
    .await;
    assert_eq!(
        not_mine.body["error"]["code"], "space.invalid",
        "dal portale gli altri si indicano con la tessera"
    );
    let wrong = as_ada(
        json!({"space_id": space, "person_id": players[0].0, "starts_at": starts,
        "participants": [{"member_number": 999, "last_name": "Verdi"}], "split": true}),
    )
    .await;
    assert_eq!(wrong.body["error"]["code"], "booking.member_not_found");
    let made = as_ada(
        json!({"space_id": space, "person_id": players[0].0, "starts_at": starts,
        "participants": numbers, "split": true}),
    )
    .await;
    assert_eq!(made.status, 201, "{}", made.body);
    let booking = made.body;
    assert_eq!(
        (
            booking["party_size"].as_i64(),
            booking["amount_cents"].as_i64()
        ),
        (Some(4), Some(4000))
    );
    let shares: Vec<i64> = booking["participants"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["share_cents"].as_i64().unwrap())
        .collect();
    assert_eq!(
        shares,
        [1000, 1000, 1000],
        "quattro quote da 10 €, una è di Ada"
    );

    // ognuno trova la sua quota fra le rate; la prenotazione si conferma con l'ultima
    let pay = |person: String| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            let charges = ok(call(
                ctx,
                &c,
                "GET",
                &format!("/api/persons/{person}/charges"),
                None,
            )
            .await);
            let installment = charges[0]["installments"][0]["id"].clone();
            assert_eq!(charges[0]["installments"][0]["amount_cents"], 1000);
            ok(call(ctx, &c, "POST", "/api/payments", Some(json!({"payer_person_id": person, "method": "cash",
                "amount_cents": 1000, "received_on": app::tenancy::today_offline(), "installment_ids": [installment]}))).await);
        }
    };
    let status = || {
        let (ctx, c) = (&ctx, c.clone());
        let path = format!(
            "/api/bookings?from={tomorrow}T00:00:00Z&to={}T00:00:00Z&space_id={space}",
            tomorrow + chrono::Duration::days(1)
        );
        async move {
            ok(call(ctx, &c, "GET", &path, None).await)[0]["status"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    for (p, _, _) in &players[..3] {
        pay(p.clone()).await;
    }
    assert_eq!(status().await, "held", "manca una quota");
    pay(players[3].0.clone()).await;
    assert_eq!(status().await, "confirmed");
}

#[laravel::test]
async fn carnet_con_gli_ingressi_contati(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let every_day: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["08:00", "22:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let mut spaces = vec![];
    for code in ["tennis-1", "tennis-2"] {
        let s = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/spaces",
            Some(json!({"section_id": unit, "code": code, "name": code})),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        ok(call(&ctx, &c, "PUT", &format!("/api/spaces/{s}/booking-settings"), Some(json!({"status": "published",
            "opening_hours": every_day, "rates": [{"code": "ora", "label": "Ora", "pricing_mode": "per_slot", "amount_cents": 3000}]}))).await);
        spaces.push(s);
    }
    // il carnet: due ingressi per 90 giorni, solo sul campo 1
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "carnet", "name": "Carnet tennis",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/pass-rule"),
        Some(json!({"units": 2, "valid_days": 90,
        "space_ids": [spaces[0]]})),
    )
    .await);
    let (ada, bea) = (
        person(&ctx, &c, "Ada", "1990-01-01").await,
        person(&ctx, &c, "Bea", "1990-01-01").await,
    );
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": ada})),
    )
    .await);
    let passes = |p: String| {
        let (ctx, c) = (&ctx, c.clone());
        async move { ok(call(ctx, &c, "GET", &format!("/api/persons/{p}/passes"), None).await) }
    };
    let pass = passes(ada.clone()).await[0].clone();
    assert_eq!(
        (pass["units_total"].as_i64(), pass["remaining"].as_i64()),
        (Some(2), Some(2))
    );

    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{}/slots?day={tomorrow}", spaces[0]),
        None,
    )
    .await);
    let book = |space: &str, who: &str, n: usize| {
        let body = json!({"space_id": space, "person_id": who, "starts_at": slots[n]["starts_at"], "pass_id": pass["id"]});
        let (ctx, c) = (&ctx, c.clone());
        async move { call(ctx, &c, "POST", "/api/bookings", Some(body)).await }
    };
    let first = book(&spaces[0], &ada, 0).await;
    assert_eq!(
        (
            first.body["status"].as_str(),
            first.body["amount_cents"].as_i64(),
            first.body["with_pass"].as_bool()
        ),
        (Some("confirmed"), Some(0), Some(true)),
        "{}",
        first.body
    );
    assert_eq!(
        book(&spaces[1], &ada, 1).await.body["error"]["code"],
        "space.invalid",
        "non vale sul campo 2"
    );
    assert_eq!(
        book(&spaces[0], &bea, 1).await.body["error"]["code"],
        "space.invalid",
        "il carnet è di Ada"
    );
    let second = book(&spaces[0], &ada, 1).await;
    assert_eq!(second.status, 201);
    let third = book(&spaces[0], &ada, 2).await;
    assert_eq!(third.body["error"]["detail"], "ingressi del carnet finiti");
    assert_eq!(passes(ada.clone()).await[0]["remaining"], 0);

    // annullata, l'ingresso torna
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!(
            "/api/bookings/{}/cancellation",
            second.body["id"].as_str().unwrap()
        ),
        Some(json!({"reason": "Pioggia"})),
    )
    .await);
    assert_eq!(passes(ada).await[0]["remaining"], 1);
}

#[laravel::test]
async fn tariffa_ai_soci_formula_per_i_gruppi_e_versioni(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let entity = ok(call(&ctx, &c, "GET", "/api/units", None).await)[0]["legal_entity_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let space = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/spaces",
        Some(json!({"section_id": unit, "code": "calcetto",
        "name": "Calcetto"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let every_day: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["08:00", "22:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let settings = |member_cents: i64| {
        json!({"status": "published", "party_max": 12, "opening_hours": every_day, "rates": [
        {"code": "soci", "label": "Soci", "pricing_mode": "per_slot", "amount_cents": member_cents,
         "condition": {"field": "booking.member", "op": "eq", "value": true}},
        {"code": "gruppi", "label": "Gruppi", "pricing_mode": "formula", "amount_cents": 4000,
         "formula": "base + max(0, booking.people - 4) * 500", "max_amount_cents": 7000}]})
    };
    let path = format!("/api/spaces/{space}/booking-settings");
    let bad = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(
            json!({"status": "published", "opening_hours": every_day, "rates": [
        {"code": "x", "label": "X", "pricing_mode": "per_slot", "amount_cents": 1,
         "condition": {"field": "booking.colore", "op": "eq", "value": 1}}]}),
        ),
    )
    .await;
    assert_eq!(
        bad.body["error"]["code"], "space.invalid",
        "campo sconosciuto nella condizione"
    );
    assert_eq!(
        call(&ctx, &c, "PUT", &path, Some(settings(2000)))
            .await
            .status,
        204
    );

    // Ada è socia, Bea no
    let socio = ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "rollover_day": "10-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": "board_resolution"}))).await)["id"].as_str().unwrap().to_owned();
    let (ada, bea) = (
        person(&ctx, &c, "Ada", "1990-01-01").await,
        person(&ctx, &c, "Bea", "1990-01-01").await,
    );
    ok(call(&ctx, &c, "POST", "/api/memberships", Some(json!({"legal_entity_id": entity, "party_id": ada,
        "membership_type_id": socio, "category": "ordinario", "admitted_on": app::tenancy::today_offline(),
        "admission_ref": "Delibera 1/2026"}))).await);
    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}&party=6"),
        None,
    )
    .await);
    assert_eq!(
        slots[0]["amount_cents"], 5000,
        "la segreteria non è socia: formula per 6 persone"
    );
    let book = |who: &str, n: usize, people: i32| {
        let body = json!({"space_id": space, "person_id": who, "starts_at": slots[n]["starts_at"], "party_size": people});
        let (ctx, c) = (&ctx, c.clone());
        async move { ok(call(ctx, &c, "POST", "/api/bookings", Some(body)).await) }
    };
    assert_eq!(book(&ada, 0, 6).await["amount_cents"], 2000, "socia");
    assert_eq!(
        book(&bea, 1, 6).await["amount_cents"],
        5000,
        "4000 + 2 persone in più"
    );
    assert_eq!(book(&bea, 2, 12).await["amount_cents"], 7000, "tetto");

    // nuova versione: le prenotazioni fatte tengono il loro prezzo e la versione
    assert_eq!(
        call(&ctx, &c, "PUT", &path, Some(settings(2500)))
            .await
            .status,
        204
    );
    assert_eq!(book(&ada, 3, 6).await["amount_cents"], 2500);
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let (versions, retired): (Vec<i32>, i64) = tenancy::run(tenant, async || {
        let versions =
            sql::query("select (rate_applied ->> 'version')::int from booking order by starts_at")
                .scalar_all()
                .await?;
        let retired = sql::query("select count(*) from space_rate where retired_at is not null")
            .scalar_one()
            .await?;
        Ok::<_, laravel::Error>((versions, retired))
    })
    .await
    .unwrap();
    assert_eq!(versions, [1, 1, 1, 2]);
    assert_eq!(retired, 2, "la versione 1 resta per lo storico");
}

#[laravel::test]
async fn campo_con_il_modulo_della_squadra(app: laravel::Application) {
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
        Some(json!({"section_id": unit, "code": "calcio-7", "name": "Calcio a 7"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let every_day: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["08:00", "22:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let path = format!("/api/spaces/{space}/booking-settings");
    let mut settings = json!({"status": "published", "party_max": 14, "opening_hours": every_day,
        "form": {"attendees": true, "fields": [
            {"key": "squadra", "label": "Nome della squadra", "type": "text", "required": true},
            {"key": "nato", "label": "Data di nascita", "type": "date", "scope": "attendee", "required": true},
            {"key": "pettorina", "label": "Pettorina", "type": "boolean", "scope": "attendee"},
            {"key": "pettorina", "label": "Doppia", "type": "text"}]}});
    let r = call(&ctx, &c, "PUT", &path, Some(settings.clone())).await;
    assert_eq!(r.body["error"]["code"], "space.invalid", "chiave ripetuta");
    settings["form"]["fields"].as_array_mut().unwrap().pop();
    assert_eq!(
        call(&ctx, &c, "PUT", &path, Some(settings)).await.status,
        204
    );
    assert_eq!(
        ok(call(&ctx, &c, "GET", &path, None).await)["form"]["fields"][0]["key"],
        "squadra"
    );
    let yaml =
        String::from_utf8(call(&ctx, &c, "GET", "/api/config/export", None).await.raw).unwrap();
    assert!(
        yaml.contains("Nome della squadra"),
        "il modulo viaggia con lo spazio"
    );
    let bookable = ok(call(&ctx, &c, "GET", "/api/bookable-spaces", None).await);
    assert_eq!(bookable[0]["form"]["attendees"], true);

    let tomorrow = (chrono::Utc::now() + chrono::Duration::days(1)).date_naive();
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    let at = slots[3]["starts_at"].as_str().unwrap().to_owned();
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    let body = |answers: Value, attendees: Value| {
        json!({"space_id": space, "person_id": ada, "starts_at": at, "party_size": 2,
               "answers": answers, "attendees": attendees})
    };
    let two = json!([{"first_name": "Ada", "last_name": "Rossi", "answers": {"nato": "1990-01-01", "pettorina": true}},
                     {"first_name": "Ugo", "last_name": "Verdi", "answers": {"nato": "1991-02-03"}}]);
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(body(json!({}), two.clone())),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "space.invalid",
        "manca la squadra: {}",
        r.body
    );
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(body(json!({"squadra": "Amici"}), json!([two[0]]))),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "space.invalid",
        "un partecipante per persona"
    );
    let made = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(body(json!({"squadra": "Amici"}), two)),
    )
    .await);
    assert_eq!(made["answers"], json!({"squadra": "Amici"}));
    assert_eq!(made["attendees"][1]["last_name"], "Verdi");
    assert_eq!(
        made["attendees"][0]["answers"],
        json!({"nato": "1990-01-01", "pettorina": true})
    );
    let iso = |t: chrono::DateTime<chrono::Utc>| t.format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let (from, to) = (
        iso(chrono::Utc::now()),
        iso(chrono::Utc::now() + chrono::Duration::days(3)),
    );
    let csv = String::from_utf8(
        call(
            &ctx,
            &c,
            "GET",
            &format!("/api/spaces/{space}/bookings/export?from={from}&to={to}&format=csv"),
            None,
        )
        .await
        .raw,
    )
    .unwrap();
    assert!(
        csv.lines()
            .next()
            .unwrap()
            .ends_with("Nome della squadra;Partecipante;Data di nascita;Pettorina"),
        "{csv}"
    );
    assert!(
        csv.contains(";Amici;Ugo Verdi;") && csv.contains(";Amici;Ada Rossi;"),
        "{csv}"
    );
}

/// Spazio condiviso (la sala pesi): più prenotazioni nello stesso orario fino ai posti, due fasce
/// nello stesso giorno, l'orario condiviso esclude lezioni e chiusure finché resta qualcuno; dal
/// portale solo i soci, la segreteria per chiunque.
#[laravel::test]
async fn sala_condivisa_coi_posti_e_solo_soci(app: laravel::Application) {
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
        Some(json!({"section_id": unit, "code": "sala-pesi", "name": "Sala pesi"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let two_bands: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| {
            (
                d.to_string(),
                json!([["09:00", "12:00"], ["15:00", "18:00"]]),
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into();
    let path = format!("/api/spaces/{space}/booking-settings");
    let mut settings = json!({"status": "published", "party_max": 3, "opening_hours": two_bands,
        "shared_capacity": 5, "access": "tutti", "booking_rules": {"slot_minutes": 60}});
    let r = call(&ctx, &c, "PUT", &path, Some(settings.clone())).await;
    assert_eq!(
        r.body["error"]["code"], "space.invalid",
        "accesso sconosciuto"
    );
    settings["access"] = json!("members");
    settings["party_max"] = json!(6);
    let r = call(&ctx, &c, "PUT", &path, Some(settings.clone())).await;
    assert_eq!(
        r.body["error"]["code"], "space.invalid",
        "6 persone su 5 posti"
    );
    settings["party_max"] = json!(3);
    assert_eq!(
        call(&ctx, &c, "PUT", &path, Some(settings)).await.status,
        204
    );
    let saved = ok(call(&ctx, &c, "GET", &path, None).await);
    assert_eq!(
        (saved["access"].as_str(), saved["shared_capacity"].as_i64()),
        (Some("members"), Some(5))
    );

    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots_of = || async {
        ok(call(
            &ctx,
            &c,
            "GET",
            &format!("/api/spaces/{space}/slots?day={tomorrow}"),
            None,
        )
        .await)
    };
    let slots = slots_of().await;
    assert_eq!(slots.as_array().unwrap().len(), 6, "9-12 e 15-18, un'ora");
    assert_eq!(slots[0]["places_left"], 5);
    let (first, first_end) = (
        slots[0]["starts_at"].as_str().unwrap().to_owned(),
        slots[0]["ends_at"].as_str().unwrap().to_owned(),
    );
    let book = |who: &str, at: &str, party: i32| json!({"space_id": space, "person_id": who, "starts_at": at, "party_size": party});
    let (ada, bea, ugo) = (
        person(&ctx, &c, "Ada", "1990-01-01").await,
        person(&ctx, &c, "Bea", "1990-01-01").await,
        person(&ctx, &c, "Ugo", "1990-01-01").await,
    );
    // la segreteria prenota per chi non è socio
    let a = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(book(&ada, &first, 3)),
    )
    .await);
    let b = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(book(&bea, &first, 2)),
    )
    .await);
    let full = call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(book(&ugo, &first, 1)),
    )
    .await;
    assert_eq!(full.body["error"]["code"], "space.busy", "posti finiti");
    let slots = slots_of().await;
    assert_eq!(
        (slots[0]["free"].as_bool(), slots[0]["places_left"].as_i64()),
        (Some(false), Some(0))
    );

    // finché c'è qualcuno, l'orario non si chiude
    let close =
        |from: &str, to: &str| json!({"starts_at": from, "ends_at": to, "reason": "Manutenzione"});
    let closures = format!("/api/spaces/{space}/closures");
    let r = call(&ctx, &c, "POST", &closures, Some(close(&first, &first_end))).await;
    assert_eq!(r.body["error"]["code"], "space.busy");
    // e l'orario chiuso non si prenota
    let (second, second_end) = (
        slots[1]["starts_at"].as_str().unwrap().to_owned(),
        slots[1]["ends_at"].as_str().unwrap().to_owned(),
    );
    ok(call(
        &ctx,
        &c,
        "POST",
        &closures,
        Some(close(&second, &second_end)),
    )
    .await);
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(book(&ugo, &second, 1)),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "space.busy");

    // annullate tutte e due, l'orario torna libero e si può chiudere
    let cancel = |id: &Value| format!("/api/bookings/{}/cancellation", id.as_str().unwrap());
    ok_204(
        call(
            &ctx,
            &c,
            "POST",
            &cancel(&a["id"]),
            Some(json!({"reason": ""})),
        )
        .await,
    );
    assert_eq!(slots_of().await[0]["places_left"], 3);
    ok_204(
        call(
            &ctx,
            &c,
            "POST",
            &cancel(&b["id"]),
            Some(json!({"reason": ""})),
        )
        .await,
    );
    ok(call(&ctx, &c, "POST", &closures, Some(close(&first, &first_end))).await);

    // insieme, in due da 3 su 5 posti: passa uno solo
    let third = slots[2]["starts_at"].as_str().unwrap().to_owned();
    let mut set = tokio::task::JoinSet::new();
    for who in [&ada, &bea] {
        let (app, slug, c, body) = (
            ctx.app.clone(),
            ctx.a.clone(),
            c.clone(),
            book(who, &third, 3),
        );
        set.spawn(
            async move { send(&app, "POST", &slug, "/api/bookings", Some(&c), Some(body)).await },
        );
    }
    let won = set
        .join_all()
        .await
        .iter()
        .filter(|r| r.status == 201)
        .count();
    assert_eq!(won, 1);

    // dal portale: Marta non è socia
    let marta = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Marta",
        "last_name": "Pesi", "birth_date": "1985-02-02", "email": "marta.pesi@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let m = crate::portal::account_for(&ctx, &c, &marta, "marta.pesi@example.org").await;
    let fourth = slots[3]["starts_at"].as_str().unwrap().to_owned();
    let r = call(
        &ctx,
        &m,
        "POST",
        "/api/bookings",
        Some(book(&marta, &fourth, 1)),
    )
    .await;
    assert_eq!(
        (
            r.status.as_u16(),
            r.body["error"]["code"].as_str(),
            r.body["error"]["detail"].as_str()
        ),
        (403, Some("space.not_allowed"), Some("solo soci"))
    );
    let bookable = ok(call(&ctx, &m, "GET", "/api/bookable-spaces", None).await);
    assert_eq!(bookable[0]["access"], "members");
}

fn ok_204(r: crate::common::Resp) {
    assert_eq!(r.status, 204, "{}", r.body);
}

/// Più turni di fila in una prenotazione (fino al massimo delle regole, nella stessa fascia) e
/// spazio aperto a tutti: si prenota dalla pagina pubblica con nome ed email e si paga col codice.
#[laravel::test]
async fn turni_di_fila_e_prenotazione_senza_accesso(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let new_space = |code: &'static str| {
        let (ctx, c, unit) = (&ctx, c.clone(), unit.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                "/api/spaces",
                Some(json!({"section_id": unit, "code": code, "name": code})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let (tennis, club) = (new_space("tennis").await, new_space("circolo").await);
    let two_bands: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| {
            (
                d.to_string(),
                json!([["09:00", "12:00"], ["15:00", "18:00"]]),
            )
        })
        .collect::<serde_json::Map<_, _>>()
        .into();
    let settings = |access: &str| {
        json!({"status": "published", "opening_hours": two_bands, "access": access,
        "booking_rules": {"slot_minutes": 60, "max_slots": 2},
        "rates": [{"code": "ora", "label": "Ora", "pricing_mode": "per_slot", "amount_cents": 1000}]})
    };
    for (space, access) in [(&tennis, "public"), (&club, "registered")] {
        let r = call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/spaces/{space}/booking-settings"),
            Some(settings(access)),
        )
        .await;
        assert_eq!(r.status, 204, "{}", r.body);
    }

    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{tennis}/slots?day={tomorrow}"),
        None,
    )
    .await);
    let at = |i: usize| slots[i]["starts_at"].as_str().unwrap().to_owned();
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    let book = |start: String, n: i32| json!({"space_id": tennis, "person_id": ada, "starts_at": start, "slots": n});
    let r = call(&ctx, &c, "POST", "/api/bookings", Some(book(at(0), 3))).await;
    assert_eq!(r.body["error"]["code"], "space.invalid", "al massimo 2");
    let r = call(&ctx, &c, "POST", "/api/bookings", Some(book(at(2), 2))).await;
    assert_eq!(
        r.body["error"]["code"], "space.invalid",
        "11-12 e 15-16 non sono di fila"
    );
    let two = ok(call(&ctx, &c, "POST", "/api/bookings", Some(book(at(0), 2))).await);
    assert_eq!(
        (two["ends_at"].as_str(), two["amount_cents"].as_i64()),
        (slots[1]["ends_at"].as_str(), Some(2000)),
        "due ore, due tariffe"
    );

    // senza accesso: solo gli spazi aperti a tutti
    let public = |method: &'static str, path: String, body: Option<Value>| {
        let (app, slug) = (ctx.app.clone(), ctx.a.clone());
        async move { send(&app, method, &slug, &path, None, body).await }
    };
    let listed = public("GET", "/api/public/bookable-spaces".into(), None)
        .await
        .body;
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    assert_eq!(
        (listed[0]["id"].as_str(), listed[0]["max_slots"].as_i64()),
        (Some(tennis.as_str()), Some(2))
    );
    assert_eq!(
        public(
            "GET",
            format!("/api/public/spaces/{club}/slots?day={tomorrow}"),
            None
        )
        .await
        .status,
        404
    );
    let open = public(
        "GET",
        format!("/api/public/spaces/{tennis}/slots?day={tomorrow}"),
        None,
    )
    .await
    .body;
    assert_eq!(
        (open[0]["free"].as_bool(), open[3]["free"].as_bool()),
        (Some(false), Some(true))
    );

    let r = public(
        "POST",
        "/api/public/bookings".into(),
        Some(json!({"space_id": club, "starts_at": at(3),
        "first_name": "Lia", "last_name": "Neri", "email": "lia@example.org"})),
    )
    .await;
    assert_eq!(r.status, 404, "il circolo vuole l'accesso");
    let crowd = public(
        "POST",
        "/api/public/bookings".into(),
        Some(
            json!({"space_id": tennis, "starts_at": at(3), "party_size": 501, "waitlist": true,
        "first_name": "Lia", "last_name": "Neri", "email": "lia@example.org"}),
        ),
    )
    .await;
    assert_eq!(
        crowd.body["error"]["code"], "space.invalid",
        "senza massimo dello spazio vale il tetto di 500 persone"
    );
    let made = public(
        "POST",
        "/api/public/bookings".into(),
        Some(json!({"space_id": tennis, "starts_at": at(3),
        "slots": 2, "first_name": "Lia", "last_name": "Neri", "email": "lia@example.org"})),
    )
    .await;
    assert_eq!(made.status, 201, "{}", made.body);
    let code = made.body["code"].as_str().unwrap().to_owned();
    assert_eq!(
        (
            code.len(),
            made.body["status"].as_str(),
            made.body["amount_cents"].as_i64()
        ),
        (12, Some("held"), Some(2000))
    );
    let again = public(
        "POST",
        "/api/public/bookings".into(),
        Some(json!({"space_id": tennis, "starts_at": at(4),
        "first_name": "Ugo", "last_name": "Neri", "email": "ugo@example.org"})),
    )
    .await;
    assert_eq!(again.body["error"]["code"], "space.busy", "16-17 è di Lia");
    let listed = ok(call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/bookings?from={tomorrow}T00:00:00Z&to={}T00:00:00Z&space_id={tennis}",
            tomorrow + chrono::Duration::days(1)
        ),
        None,
    )
    .await);
    assert!(
        listed
            .as_array()
            .unwrap()
            .iter()
            .any(|b| b["person_name"] == "Lia Neri"),
        "la segreteria la vede"
    );

    assert_eq!(
        public(
            "POST",
            "/api/public/booking-payments".into(),
            Some(json!({"code": "NONESISTE000"}))
        )
        .await
        .status,
        404
    );
    let checkout = public(
        "POST",
        "/api/public/booking-payments".into(),
        Some(json!({"code": code})),
    )
    .await;
    assert_eq!(
        (
            checkout.status.as_u16(),
            checkout.body["amount_cents"].as_i64()
        ),
        (201, Some(2000)),
        "{}",
        checkout.body
    );
    // dal provider si torna alla pagina firmata della prenotazione
    assert!(
        checkout.body["checkout_url"]
            .as_str()
            .unwrap()
            .contains(&format!("?back=/prenotazione/{code}%3Ff%3D")),
        "{}",
        checkout.body
    );

    // chi torna indietro dalla pagina del provider può ripartire: l'incasso lasciato a metà si
    // annulla e il nuovo chiede di nuovo l'intero
    let again = public(
        "POST",
        "/api/public/booking-payments".into(),
        Some(json!({"code": code})),
    )
    .await;
    assert_eq!(
        (again.status.as_u16(), again.body["amount_cents"].as_i64()),
        (201, Some(2000)),
        "{}",
        again.body
    );
    let first = checkout.body["provider_ref"].as_str().unwrap().to_owned();
    let first_payment = tenancy::run(ctx.tenant(&ctx.a).await, async || {
        Payment::query()
            .filter(Payment::provider_ref.eq(first.as_str()))
            .first()
            .await
    })
    .await
    .unwrap()
    .unwrap();
    assert_eq!(first_payment.status, "cancelled");
    let checkout = again;

    // pagina di pagamento aperta e abbandonata: il posto torna libero, non dopo un giorno
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        Booking::query()
            .filter(Booking::code.eq(code.as_str()))
            .update_values(values! { hold_expires_at: db::raw!("now() - interval '1 minute'") })
            .await?;
        Payment::query()
            .filter(Payment::provider_ref.eq(checkout.body["provider_ref"].as_str().unwrap()))
            .update_values(values! { created_at: db::raw!("now() - interval '40 minutes'") })
            .await
    })
    .await
    .unwrap();
    app::actions::bookings::expire_holds().await.unwrap();
    let status = tenancy::run(tenant, async || {
        Ok::<_, laravel::Error>(
            Booking::query()
                .filter(Booking::code.eq(code.as_str()))
                .first_or_fail()
                .await?
                .status,
        )
    })
    .await
    .unwrap();
    assert_eq!(status, "cancelled");
}

/// Le email della prenotazione di una persona, dalla più vecchia: modello, stato e link firmato.
async fn mails(ctx: &crate::common::Ctx, email: &str) -> Vec<(String, Value)> {
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        sql::query(
            "select template, payload from message where recipient = $1 and template like 'booking%' order by queued_at, id",
        )
        .bind(email)
        .all()
        .await
    })
    .await
    .unwrap()
}

/// Il codice di una prenotazione, come lo legge il lettore all'ingresso.
async fn booking_code(tenant: uuid::Uuid, id: &str) -> String {
    let id = id.parse::<uuid::Uuid>().unwrap();
    tenancy::run(tenant, async || {
        let booking = Booking::find_or_fail(id).await?;
        Ok::<_, laravel::Error>(booking.code.expect("la prenotazione ha il codice"))
    })
    .await
    .unwrap()
}

/// Il percorso dopo `/prenotazione/` del link firmato: `CODICE?f=FIRMA`.
fn link_of(payload: &Value) -> String {
    let link = payload["secret_link"].as_str().unwrap();
    link.split("/prenotazione/").nth(1).unwrap().to_owned()
}

/// Stato predefinito «in attesa», pagamento sul posto, prezzo unico per più turni, lista
/// d'attesa: le email col link firmato per vedere, annullare e prendere il posto liberato.
#[laravel::test]
async fn in_attesa_sul_posto_e_lista_d_attesa(app: laravel::Application) {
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
        Some(json!({"section_id": unit, "code": "sala-prove", "name": "Sala prove"})),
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
    let path = format!("/api/spaces/{space}/booking-settings");
    let mut settings = json!({"status": "published", "opening_hours": mornings,
        "booking_rules": {"slot_minutes": 60, "max_slots": 2, "run_pricing": "once", "default_status": "pending", "cancel_hours": 1,
                          "payment_methods": ["online", "on_site"], "waitlist": true},
        "rates": [{"code": "ora", "label": "Ora", "pricing_mode": "per_slot", "amount_cents": 1000}]});
    settings["booking_rules"]["payment_methods"] = json!(["bonifico"]);
    assert_eq!(
        call(&ctx, &c, "PUT", &path, Some(settings.clone()))
            .await
            .body["error"]["code"],
        "space.invalid"
    );
    settings["booking_rules"]["payment_methods"] = json!(["online", "on_site"]);
    assert_eq!(
        call(&ctx, &c, "PUT", &path, Some(settings)).await.status,
        204
    );

    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    assert_eq!(
        slots[0]["run_cents"],
        json!([1000, 1000]),
        "prezzo unico: due turni costano come uno"
    );
    let first = slots[0]["starts_at"].as_str().unwrap().to_owned();

    let new_person = |first: &'static str, email: &'static str| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first, "last_name": "Prove",
                "birth_date": "1985-02-02", "email": email})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let marta = new_person("Marta", "marta.prove@example.org").await;
    let ugo = new_person("Ugo", "ugo.prove@example.org").await;
    let m = crate::portal::account_for(&ctx, &c, &marta, "marta.prove@example.org").await;

    // Marta dal portale, due turni, paga sul posto: in attesa della segreteria, non trattenuta
    let r = call(
        &ctx,
        &m,
        "POST",
        "/api/bookings",
        Some(json!({"space_id": space, "person_id": marta,
        "starts_at": first, "slots": 2, "payment_method": "bonifico"})),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "space.invalid");
    let mine = ok(call(
        &ctx,
        &m,
        "POST",
        "/api/bookings",
        Some(json!({"space_id": space, "person_id": marta,
        "starts_at": first, "slots": 2, "payment_method": "on_site"})),
    )
    .await);
    assert_eq!(
        (
            mine["status"].as_str(),
            mine["amount_cents"].as_i64(),
            mine["hold_expires_at"].is_null()
        ),
        (Some("pending"), Some(1000), true)
    );
    // l'orario è occupato: Ugo va in lista d'attesa (la segreteria per lui)
    let busy = call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(json!({"space_id": space, "person_id": ugo, "starts_at": first})),
    )
    .await;
    assert_eq!(busy.body["error"]["code"], "space.busy");
    let waiting = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(json!({"space_id": space, "person_id": ugo,
        "starts_at": first, "waitlist": true})),
    )
    .await);
    assert_eq!(
        (waiting["status"].as_str(), waiting["amount_cents"].as_i64()),
        (Some("waitlist"), Some(0))
    );

    // la segreteria conferma Marta; le email portano lo stato e il link firmato
    let confirm = |id: &Value| format!("/api/bookings/{}/confirmation", id.as_str().unwrap());
    assert_eq!(
        call(&ctx, &c, "POST", &confirm(&mine["id"]), None)
            .await
            .status,
        204
    );
    let sent = mails(&ctx, "marta.prove@example.org").await;
    let statuses: Vec<&str> = sent
        .iter()
        .map(|(_, p)| p["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["pending", "confirmed"]);
    let link = link_of(&sent[1].1);
    let (code, _) = link.split_once("?f=").unwrap();
    let public = |method: &'static str, path: String| {
        let (app, slug) = (ctx.app.clone(), ctx.a.clone());
        async move { send(&app, method, &slug, &path, None, None).await }
    };
    assert_eq!(
        public("GET", format!("/api/public/bookings/{code}?f=falsa"))
            .await
            .status,
        404
    );
    let seen = public("GET", format!("/api/public/bookings/{link}")).await;
    assert_eq!(
        (
            seen.status.as_u16(),
            seen.body["status"].as_str(),
            seen.body["can_cancel"].as_bool()
        ),
        (200, Some("confirmed"), Some(true)),
        "{}",
        seen.body
    );

    // Marta annulla dal link: Ugo riceve l'email del posto liberato e lo prende dal suo link
    let cancelled = public(
        "POST",
        format!("/api/public/bookings/{}", link.replacen('?', "/cancel?", 1)),
    )
    .await;
    assert_eq!(cancelled.body["status"], "cancelled", "{}", cancelled.body);
    let ugo_mails = mails(&ctx, "ugo.prove@example.org").await;
    let free = ugo_mails
        .iter()
        .find(|(t, _)| t == "booking-place-free")
        .expect("email del posto liberato");
    let ugo_link = link_of(&free.1);
    let claimed = public(
        "POST",
        format!(
            "/api/public/bookings/{}",
            ugo_link.replacen('?', "/claim?", 1)
        ),
    )
    .await;
    assert_eq!(
        (
            claimed.body["status"].as_str(),
            claimed.body["can_pay"].as_bool(),
            claimed.body["amount_cents"].as_i64()
        ),
        (Some("held"), Some(true), Some(1000)),
        "{}",
        claimed.body
    );
    let again = public(
        "POST",
        format!(
            "/api/public/bookings/{}",
            ugo_link.replacen('?', "/claim?", 1)
        ),
    )
    .await;
    assert_eq!(
        again.body["error"]["code"], "space.invalid",
        "non è più in lista"
    );

    // la segreteria rifiuta: l'orario si libera, Ugo riceve il motivo
    let reject = format!(
        "/api/bookings/{}/rejection",
        waiting["id"].as_str().unwrap()
    );
    assert_eq!(
        call(
            &ctx,
            &c,
            "POST",
            &reject,
            Some(json!({"reason": "Sala in manutenzione"}))
        )
        .await
        .status,
        204
    );
    let last = mails(&ctx, "ugo.prove@example.org").await.pop().unwrap();
    assert_eq!(
        (last.1["status"].as_str(), last.1["reason"].as_str()),
        (Some("rejected"), Some("Sala in manutenzione"))
    );
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    assert_eq!(slots[0]["free"], true);
}

#[laravel::test]
async fn la_segreteria_sposta_cambia_stato_e_incassa(app: laravel::Application) {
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
        Some(json!({"section_id": unit, "code": "sala-riunioni", "name": "Sala riunioni"})),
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
    let path = format!("/api/spaces/{space}/booking-settings");
    let mut settings = json!({"status": "published", "opening_hours": mornings,
        "booking_rules": {"slot_minutes": 60, "max_slots": 3, "run_pricing": "formula",
                          "run_formula": "booking.turni * 2",
                          "payment_methods": ["online", "on_site"]},
        "form": {"fields": [{"key": "motivo", "label": "Motivo", "type": "text", "required": true}]},
        "rates": [{"code": "ora", "label": "Ora", "pricing_mode": "per_slot", "amount_cents": 1000}]});
    let r = call(&ctx, &c, "PUT", &path, Some(settings.clone())).await;
    assert_eq!(
        r.body["error"]["code"], "space.invalid",
        "campo sconosciuto"
    );
    // dal secondo turno metà prezzo
    settings["booking_rules"]["run_formula"] = json!("base * (0.5 if booking.slots >= 2 else 1)");
    ok_204(call(&ctx, &c, "PUT", &path, Some(settings)).await);

    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    assert_eq!(slots[0]["run_cents"], json!([1000, 1000, 1500]));
    let at = |i: usize| slots[i]["starts_at"].as_str().unwrap().to_owned();

    let marta = person(&ctx, &c, "Marta", "1980-01-01").await;
    let ugo = person(&ctx, &c, "Ugo", "1981-01-01").await;
    let book = |who: String, from: String| {
        let (ctx, c, space) = (&ctx, c.clone(), space.clone());
        async move {
            call(
                ctx,
                &c,
                "POST",
                "/api/bookings",
                Some(
                    json!({"space_id": space, "person_id": who, "starts_at": from,
                            "payment_method": "on_site", "answers": {"motivo": "Riunione"}}),
                ),
            )
            .await
        }
    };
    let mine = ok(book(marta.clone(), at(0)).await);
    assert_eq!(
        (mine["status"].as_str(), mine["due_cents"].as_i64()),
        (Some("confirmed"), Some(1000))
    );
    let id = mine["id"].as_str().unwrap().to_owned();

    // spostata alle 10 per due turni, coi dati corretti: il prezzo resta quello pattuito
    let change = |body: Value| {
        let (ctx, c, id) = (&ctx, c.clone(), id.clone());
        async move { call(ctx, &c, "PUT", &format!("/api/bookings/{id}"), Some(body)).await }
    };
    let r = change(json!({"starts_at": at(1), "slots": 2, "party_size": 1, "answers": {}})).await;
    assert_eq!(r.body["error"]["code"], "space.invalid", "manca il motivo");
    ok_204(
        change(json!({"starts_at": at(1), "slots": 2, "party_size": 1,
                      "answers": {"motivo": "Assemblea"}}))
        .await,
    );
    let day = |closed: bool| {
        let (ctx, c) = (&ctx, c.clone());
        let q = format!(
            "/api/bookings?from={}T00:00:00Z&to={}T00:00:00Z&closed={closed}",
            tomorrow - chrono::Duration::days(1),
            tomorrow + chrono::Duration::days(2)
        );
        async move { ok(call(ctx, &c, "GET", &q, None).await) }
    };
    let list = day(false).await;
    let moved = &list.as_array().unwrap()[0];
    assert_eq!(
        (
            moved["starts_at"].as_str(),
            moved["ends_at"].as_str(),
            moved["answers"]["motivo"].as_str(),
            moved["amount_cents"].as_i64()
        ),
        (
            Some(at(1).as_str()),
            slots[2]["ends_at"].as_str(),
            Some("Assemblea"),
            Some(1000)
        )
    );
    // il vecchio orario è libero, il nuovo no
    let other = ok(book(ugo, at(0)).await);
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/bookings/{}", other["id"].as_str().unwrap()),
        Some(json!({"starts_at": at(1), "slots": 1, "party_size": 1, "answers": {"motivo": "x"}})),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "space.busy");

    // stati: non si è presentata, poi in attesa, poi confermata (la segreteria va da ogni stato)
    let status = |to: &'static str| {
        let (ctx, c, id) = (&ctx, c.clone(), id.clone());
        async move {
            call(
                ctx,
                &c,
                "POST",
                &format!("/api/bookings/{id}/status"),
                Some(json!({"status": to})),
            )
            .await
        }
    };
    ok_204(status("no_show").await);
    ok_204(status("pending").await);
    ok_204(status("confirmed").await);

    // segnata pagata in contanti dalla segreteria
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(
            json!({"payer_person_id": marta, "method": "cash", "amount_cents": 1000,
                    "received_on": app::tenancy::today_offline(),
                    "installment_ids": [moved["installment_id"]]}),
        ),
    )
    .await;
    assert_eq!(r.status, 201, "{}", r.body);

    // annullata quella di Ugo: sparisce dalle aperte, resta fra tutte
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/bookings/{}/status", other["id"].as_str().unwrap()),
        Some(json!({"status": "cancelled", "reason": "Sala chiusa"})),
    )
    .await;
    ok_204(r);
    let open = day(false).await;
    assert_eq!(open.as_array().unwrap().len(), 1);
    assert_eq!(
        (open[0]["paid"].as_bool(), open[0]["due_cents"].as_i64()),
        (Some(true), Some(0))
    );
    let all = day(true).await;
    let statuses: Vec<&str> = all
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["cancelled", "confirmed"]);
}

#[laravel::test]
async fn museo_col_tariffario_e_la_tariffa_del_gruppo(app: laravel::Application) {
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
        Some(json!({"section_id": unit, "code": "museo", "name": "Museo civico"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/standing-groups",
        Some(json!({"code": "amici", "name": "Amici del museo", "section_id": unit})),
    )
    .await);
    let list = |items: Value| json!({"code": "museo-tariffe", "name": "Biglietti del museo", "items": items});
    let items = json!([
        {"code": "intero", "label": "Intero", "amount_cents": 1000},
        {"code": "ridotto", "label": "Ridotto", "amount_cents": 600},
        {"code": "amici", "label": "Amici del museo", "amount_cents": 400,
         "condition": {"field": "person.standing_groups", "op": "contains", "value": "amici"}}]);
    let bad = json!([{"code": "x", "label": "X", "amount_cents": 1,
        "condition": {"field": "person.colore", "op": "eq", "value": "blu"}}]);
    assert_eq!(
        call(&ctx, &c, "POST", "/api/price-lists", Some(list(bad)))
            .await
            .body["error"]["code"],
        "space.invalid"
    );
    let made = ok(call(&ctx, &c, "POST", "/api/price-lists", Some(list(items))).await);
    let list_id = made["id"].as_str().unwrap().to_owned();
    assert_eq!(made["items"].as_array().unwrap().len(), 3);

    let mornings: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["09:00", "12:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let path = format!("/api/spaces/{space}/booking-settings");
    let mut settings = json!({"status": "published", "opening_hours": mornings, "access": "public",
        "shared_capacity": 30, "price_list": "non-esiste",
        "booking_rules": {"slot_minutes": 60, "payment_methods": ["on_site"]}});
    assert_eq!(
        call(&ctx, &c, "PUT", &path, Some(settings.clone()))
            .await
            .body["error"]["code"],
        "space.invalid"
    );
    settings["price_list"] = json!("museo-tariffe");
    ok_204(call(&ctx, &c, "PUT", &path, Some(settings)).await);
    assert_eq!(
        ok(call(&ctx, &c, "GET", &path, None).await)["price_list"],
        "museo-tariffe"
    );

    // la segreteria vede tutte le tariffe, la pagina pubblica solo quelle per tutti
    let mine = ok(call(&ctx, &c, "GET", "/api/bookable-spaces", None).await);
    let museum = mine
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == space.as_str())
        .unwrap();
    assert_eq!(museum["prices"].as_array().unwrap().len(), 3);
    assert_eq!(museum["prices"][2]["restricted"], true);
    let open = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/public/bookable-spaces",
        None,
        None,
    )
    .await
    .body;
    let museum = open
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == space.as_str())
        .unwrap();
    assert_eq!(museum["prices"].as_array().unwrap().len(), 2);

    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    assert_eq!(slots[0]["amount_cents"], 400, "da 4 euro");
    let at = |i: usize| slots[i]["starts_at"].as_str().unwrap().to_owned();

    // Marta è fra gli amici del museo, Ugo no
    let new_person = |first: &'static str, email: &'static str| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            ok(call(ctx, &c, "POST", "/api/persons",
                Some(json!({"first_name": first, "last_name": "Museo", "birth_date": "1980-03-03", "email": email}))).await)["id"]
                .as_str().unwrap().to_owned()
        }
    };
    let marta = new_person("Marta", "marta.museo@example.org").await;
    let ugo = new_person("Ugo", "ugo.museo@example.org").await;
    let groups = ok(call(&ctx, &c, "GET", "/api/standing-groups", None).await);
    let amici = groups
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["code"] == "amici")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/standing-groups/{amici}/members"),
        Some(json!({"person_id": marta, "valid_from": "2024-01-01"})),
    )
    .await);
    let m = crate::portal::account_for(&ctx, &c, &marta, "marta.museo@example.org").await;
    let u = crate::portal::account_for(&ctx, &c, &ugo, "ugo.museo@example.org").await;
    let book = |cookie: String, person: String, tickets: Value| {
        let (ctx, space, from) = (&ctx, space.clone(), at(0));
        async move {
            call(
                ctx,
                &cookie,
                "POST",
                "/api/bookings",
                Some(
                    json!({"space_id": space, "person_id": person, "starts_at": from,
                            "payment_method": "on_site", "tickets": tickets}),
                ),
            )
            .await
        }
    };
    let r = book(
        u.clone(),
        ugo.clone(),
        json!([{"code": "amici", "quantity": 1}]),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "space.invalid",
        "Ugo non è fra gli amici"
    );
    let r = book(u.clone(), ugo.clone(), json!([])).await;
    assert_eq!(r.body["error"]["code"], "space.invalid", "nessuna tariffa");
    let made = ok(book(
        m.clone(),
        marta.clone(),
        json!([{"code": "intero", "quantity": 1}, {"code": "amici", "quantity": 2}]),
    )
    .await);
    assert_eq!(
        (made["party_size"].as_i64(), made["amount_cents"].as_i64()),
        (Some(3), Some(1800))
    );
    assert_eq!(
        made["tickets"],
        json!([{"code": "intero", "quantity": 1, "label": "Intero", "amount_cents": 1000},
               {"code": "amici", "quantity": 2, "label": "Amici del museo", "amount_cents": 400}])
    );

    // dalla pagina pubblica la tariffa degli amici non c'è
    let public = |tickets: Value| {
        let (app, slug, space, from) = (ctx.app.clone(), ctx.a.clone(), space.clone(), at(1));
        async move {
            send(&app, "POST", &slug, "/api/public/bookings", None,
                Some(json!({"space_id": space, "starts_at": from, "first_name": "Lia", "last_name": "Neri",
                            "email": "marta.museo@example.org", "payment_method": "on_site", "tickets": tickets}))).await
        }
    };
    assert_eq!(
        public(json!([{"code": "amici", "quantity": 1}])).await.body["error"]["code"],
        "space.invalid"
    );
    let r = public(json!([{"code": "ridotto", "quantity": 2}])).await;
    assert_eq!(
        (r.status.as_u16(), r.body["amount_cents"].as_i64()),
        (201, Some(1200)),
        "{}",
        r.body
    );

    // un tariffario usato non si toglie
    let r = call(
        &ctx,
        &c,
        "DELETE",
        &format!("/api/price-lists/{list_id}"),
        None,
    )
    .await;
    assert_eq!(r.body["error"]["code"], "space.invalid");
}

#[laravel::test]
async fn periodi_chiusure_e_festivita(app: laravel::Application) {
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
        Some(json!({"section_id": unit, "code": "parcheggio", "name": "Parcheggio"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/price-lists",
        Some(json!({"code": "sosta", "name": "Sosta",
        "items": [{"code": "auto", "label": "Auto", "amount_cents": 300}]})),
    )
    .await);
    let all_days = |band: Value| -> Value {
        ["mo", "tu", "we", "th", "fr", "sa", "su"]
            .iter()
            .map(|d| (d.to_string(), json!([band.clone()])))
            .collect::<serde_json::Map<_, _>>()
            .into()
    };
    let today = app::tenancy::today_offline();
    let day = |n: i64| today + chrono::Duration::days(n);
    // in un anno qualunque: conta solo giorno e mese
    let yearly = |d: chrono::NaiveDate| chrono::Datelike::with_year(&d, 2000).unwrap_or(d);
    let path = format!("/api/spaces/{space}/booking-settings");
    let mut settings = json!({"status": "published", "opening_hours": all_days(json!(["09:00", "12:00"])),
        "shared_capacity": 10, "booking_rules": {"slot_minutes": 60, "payment_methods": ["on_site"]},
        "periods": [
            {"code": "fiera", "name": "Fiera", "kind": "open", "starts_on": day(1), "ends_on": day(3),
             "hours": all_days(json!({"from": "15:00", "to": "17:00", "minutes": 30, "capacity": 2, "price_list": "sosta"}))},
            {"code": "chiuso", "name": "Chiuso ogni anno", "kind": "closed", "yearly": true,
             "starts_on": yearly(day(2)), "ends_on": yearly(day(2))}]});
    let mut wrong = settings.clone();
    wrong["periods"][0]["hours"] =
        all_days(json!({"from": "15:00", "to": "17:00", "price_list": "boh"}));
    assert_eq!(
        call(&ctx, &c, "PUT", &path, Some(wrong)).await.body["error"]["code"],
        "space.invalid"
    );
    ok_204(call(&ctx, &c, "PUT", &path, Some(settings.clone())).await);
    let saved = ok(call(&ctx, &c, "GET", &path, None).await);
    assert_eq!(saved["periods"].as_array().unwrap().len(), 2);

    // le fasce per il calendario della segreteria: l'orario normale, la fiera, il giorno chiuso
    let hours = ok(call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/bookable-spaces/hours?from={}&to={}&space_id={space}",
            day(0),
            day(2)
        ),
        None,
    )
    .await);
    let bands: Vec<(String, &str, &str, i64, i64)> = hours
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            (
                h["day"].as_str().unwrap().to_owned(),
                h["from"].as_str().unwrap(),
                h["to"].as_str().unwrap(),
                h["slot_minutes"].as_i64().unwrap(),
                h["capacity"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        bands,
        vec![
            (day(0).to_string(), "09:00", "12:00", 60, 10),
            (day(1).to_string(), "15:00", "17:00", 30, 2)
        ]
    );
    let too_long = format!("/api/bookable-spaces/hours?from={}&to={}", day(0), day(70));
    assert_eq!(call(&ctx, &c, "GET", &too_long, None).await.status, 400);

    let slots = |n: i64| {
        let (ctx, c, space) = (&ctx, c.clone(), space.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "GET",
                &format!("/api/spaces/{space}/slots?day={}", day(n)),
                None,
            )
            .await)
        }
    };
    // nel periodo: turni di mezz'ora dalle 15 alle 17, due posti e il tariffario della fascia
    let fair = slots(1).await;
    let times: Vec<String> = fair
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            let at =
                chrono::DateTime::parse_from_rfc3339(s["starts_at"].as_str().unwrap()).unwrap();
            at.with_timezone(&chrono_tz::Europe::Rome)
                .format("%H:%M")
                .to_string()
        })
        .collect();
    assert_eq!(times, ["15:00", "15:30", "16:00", "16:30"]);
    assert_eq!(
        (
            fair[0]["places_left"].as_i64(),
            fair[0]["prices"][0]["code"].as_str()
        ),
        (Some(2), Some("auto"))
    );
    assert!(
        slots(2).await.as_array().unwrap().is_empty(),
        "chiuso ogni anno"
    );
    assert_eq!(
        slots(4).await.as_array().unwrap().len(),
        3,
        "fuori dal periodo l'orario normale"
    );

    // la capienza della fascia vale anche prenotando
    let book = |tickets: i32| {
        let (ctx, c, space, at) = (&ctx, c.clone(), space.clone(), fair[0]["starts_at"].clone());
        async move {
            call(ctx, &c, "POST", "/api/bookings",
                Some(json!({"space_id": space, "person_id": person_of(ctx, &c).await, "starts_at": at,
                            "payment_method": "on_site", "tickets": [{"code": "auto", "quantity": tickets}]}))).await
        }
    };
    let made = ok(book(2).await);
    assert_eq!(
        (made["party_size"].as_i64(), made["amount_cents"].as_i64()),
        (Some(2), Some(600))
    );
    assert_eq!(book(1).await.body["error"]["code"], "space.busy");

    // festività: chiude solo se lo spazio le segue
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/holidays",
        Some(json!({"starts_on": day(3), "name": "Patrono"})),
    )
    .await);
    assert_eq!(slots(3).await.as_array().unwrap().len(), 4);
    settings["closed_on_holidays"] = json!(true);
    ok_204(call(&ctx, &c, "PUT", &path, Some(settings)).await);
    assert!(
        slots(3).await.as_array().unwrap().is_empty(),
        "chiuso per la festività"
    );
}

async fn person_of(ctx: &crate::common::Ctx, c: &str) -> String {
    ok(call(
        ctx,
        c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Gino", "last_name": "Sosta", "birth_date": "1970-01-01"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[laravel::test]
async fn regole_da_biglietteria(app: laravel::Application) {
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
        Some(json!({"section_id": unit, "code": "visite", "name": "Visite guidate"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let all_day: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["00:00", "23:59"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let path = format!("/api/spaces/{space}/booking-settings");
    let mut settings = json!({"status": "published", "opening_hours": all_day, "access": "public",
        "shared_capacity": 20,
        "booking_rules": {"slot_minutes": 15, "payment_methods": ["on_site"], "max_per_person": 0}});
    assert_eq!(
        call(&ctx, &c, "PUT", &path, Some(settings.clone()))
            .await
            .body["error"]["code"],
        "space.invalid"
    );
    settings["booking_rules"] = json!({"slot_minutes": 15, "payment_methods": ["on_site"], "max_per_person": 1,
        "min_advance_hours": 2, "running": true, "reschedule_hours": 1, "cancel_hours": 1});
    ok_204(call(&ctx, &c, "PUT", &path, Some(settings)).await);

    let now = chrono::Utc::now();
    let at = |s: &Value| chrono::DateTime::parse_from_rfc3339(s.as_str().unwrap()).unwrap();
    let today = app::tenancy::today_offline();
    let public_slots = |n: i64| {
        let (app, slug, space) = (ctx.app.clone(), ctx.a.clone(), space.clone());
        let day = today + chrono::Duration::days(n);
        async move {
            send(
                &app,
                "GET",
                &slug,
                &format!("/api/public/spaces/{space}/slots?day={day}"),
                None,
                None,
            )
            .await
            .body
        }
    };
    let book = |email: &'static str, from: Value| {
        let (app, slug, space) = (ctx.app.clone(), ctx.a.clone(), space.clone());
        async move {
            send(&app, "POST", &slug, "/api/public/bookings", None,
                Some(json!({"space_id": space, "starts_at": from, "first_name": "Ada", "last_name": "Visite",
                            "email": email, "payment_method": "on_site"}))).await
        }
    };
    // oggi: il turno in corso si prenota, quelli entro le due ore no
    let todays = public_slots(0).await;
    let list = todays.as_array().unwrap();
    if let Some(running) = list
        .iter()
        .find(|s| at(&s["starts_at"]) <= now && at(&s["ends_at"]) > now)
    {
        assert_eq!(running["free"], true, "turno in corso");
    }
    if let Some(soon) = list.iter().find(|s| {
        at(&s["starts_at"]) > now && at(&s["starts_at"]) < now + chrono::Duration::minutes(90)
    }) {
        assert_eq!(soon["free"], false, "entro l'anticipo minimo");
        let r = book("altra.visite@example.org", soon["starts_at"].clone()).await;
        assert_eq!(r.body["error"]["code"], "space.invalid");
    }

    // domani: una prenotazione aperta per persona
    let tomorrow = public_slots(1).await;
    let made = book("ada.visite@example.org", tomorrow[40]["starts_at"].clone()).await;
    assert_eq!(made.status, 201, "{}", made.body);
    let again = book("ada.visite@example.org", tomorrow[44]["starts_at"].clone()).await;
    assert_eq!(
        again.body["error"]["code"], "space.invalid",
        "una per persona"
    );

    // dal link: QR, cambio data in un altro giorno, stessi turni e persone
    let (code, f) = (
        made.body["code"].as_str().unwrap().to_owned(),
        made.body["signature"].as_str().unwrap().to_owned(),
    );
    let link =
        |action: &str, extra: &str| format!("/api/public/bookings/{code}{action}?f={f}{extra}");
    let shown = send(&ctx.app, "GET", &ctx.a, &link("", ""), None, None)
        .await
        .body;
    assert_eq!(shown["can_reschedule"], true);
    assert!(shown["qr_svg"].as_str().unwrap().contains("<svg"));
    let other_day = today + chrono::Duration::days(2);
    let free = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &link("/slots", &format!("&day={other_day}")),
        None,
        None,
    )
    .await
    .body;
    let target = free[20]["starts_at"].clone();
    // come a pagamento: la prenotazione porta la sua tariffa
    let tenant = ctx.tenant(&ctx.a).await;
    app::tenancy::run(tenant, async || {
        app::sql::query("update booking set rate_applied = '{\"slots\": 1}' where code = $1")
            .bind(&code)
            .exec()
            .await
    })
    .await
    .unwrap();
    let moved = send(
        &ctx.app,
        "POST",
        &ctx.a,
        &link("/reschedule", ""),
        None,
        Some(json!({"starts_at": target})),
    )
    .await;
    assert_eq!(moved.status, 200, "{}", moved.body);
    assert_eq!(moved.body["starts_at"], target);
    assert_eq!(
        moved.body["cancel_until"], shown["cancel_until"],
        "spostandola non si allunga il termine per annullare"
    );
    let bad = send(
        &ctx.app,
        "POST",
        &ctx.a,
        &link("/reschedule", "").replace(&f, "firma-falsa"),
        None,
        Some(json!({"starts_at": target})),
    )
    .await;
    assert_eq!(bad.status, 404);

    // all'ingresso: non è di oggi
    let lists = format!("/api/spaces/{space}/checkin-lists");
    ok_204(
        call(
            &ctx,
            &c,
            "PUT",
            &lists,
            Some(json!([{"code": "ingresso", "name": "Ingresso"}])),
        )
        .await,
    );
    let list = ok(call(&ctx, &c, "GET", &lists, None).await)[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let scan = format!("/api/checkin-lists/{list}/scan");
    let r = ok(call(
        &ctx,
        &c,
        "POST",
        &scan,
        Some(json!({"code": code.to_lowercase()})),
    )
    .await);
    assert_eq!(r["result"], "not_today");
}

#[laravel::test]
async fn liste_d_ingresso_volontari_e_senza_rete(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let new_space = |code: &'static str| {
        let (ctx, c, unit) = (&ctx, c.clone(), unit.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                "/api/spaces",
                Some(json!({"section_id": unit, "code": code, "name": code})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let (sagra, other) = (new_space("sagra").await, new_space("altro").await);
    let all_day: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["00:00", "23:59"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    for s in [&sagra, &other] {
        ok_204(
            call(
                &ctx,
                &c,
                "PUT",
                &format!("/api/spaces/{s}/booking-settings"),
                Some(
                    json!({"status": "published", "opening_hours": all_day, "shared_capacity": 50,
                        "booking_rules": {"slot_minutes": 15, "payment_methods": ["on_site"]}}),
                ),
            )
            .await,
        );
    }
    // oggi, più tardi (servono turni liberi dopo adesso)
    let today = app::tenancy::today_offline();
    let now = chrono::Utc::now();
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{sagra}/slots?day={today}"),
        None,
    )
    .await);
    let Some(later) = slots.as_array().unwrap().iter().find(|s| {
        chrono::DateTime::parse_from_rfc3339(s["starts_at"].as_str().unwrap()).unwrap()
            > now + chrono::Duration::minutes(2)
    }) else {
        return;
    };
    let at = later["starts_at"].clone();
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let book = |space: String, first: &'static str, party: i32| {
        let (ctx, c, at) = (&ctx, c.clone(), at.clone());
        async move {
            let who = person(ctx, &c, first, "1980-01-01").await;
            let id = ok(call(ctx, &c, "POST", "/api/bookings",
                Some(json!({"space_id": space, "person_id": who, "starts_at": at, "party_size": party,
                            "payment_method": "on_site"}))).await)["id"]
                .as_str()
                .unwrap()
                .to_owned();
            let code = booking_code(tenant, &id).await;
            (id, code)
        }
    };
    let (mario_id, mario) = book(sagra.clone(), "Mario", 4).await;
    let (_, anna) = book(sagra.clone(), "Anna", 1).await;
    let (_, elsewhere) = book(other.clone(), "Ugo", 1).await;

    // due ingressi della sagra; uno solo in rete
    let lists = format!("/api/spaces/{sagra}/checkin-lists");
    ok_204(call(&ctx, &c, "PUT", &lists, Some(json!([
        {"code": "cancello", "name": "Cancello"}, {"code": "sala", "name": "Sala", "allow_offline": false}]))).await);
    let saved = ok(call(&ctx, &c, "GET", &lists, None).await);
    let id_of = |code: &str| {
        saved
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["code"] == code)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (gate, hall) = (id_of("cancello"), id_of("sala"));
    assert_eq!(saved[0]["expected"], 2, "{saved}");
    let all = ok(call(&ctx, &c, "GET", "/api/checkin-lists", None).await);
    assert!(all.as_array().unwrap().len() >= 2);

    let scan = |l: &str, code: String| {
        let (ctx, c, path) = (&ctx, c.clone(), format!("/api/checkin-lists/{l}/scan"));
        async move { ok(call(ctx, &c, "POST", &path, Some(json!({"code": code}))).await) }
    };
    let first = scan(
        &gate,
        format!("https://x/prenotazione/{}?f=abc", mario.to_lowercase()),
    )
    .await;
    assert_eq!(
        (first["result"].as_str(), first["people"].as_i64()),
        (Some("ok"), Some(4))
    );
    let holder = first["holder"].as_str().unwrap();
    assert!(
        holder.starts_with("Mario ") && holder.ends_with('.'),
        "nome e iniziale: {holder}"
    );
    let again = scan(&gate, mario.clone()).await;
    assert_eq!(again["result"], "already");
    assert!(again["previous_at"].is_string());
    assert_eq!(
        scan(&hall, mario.clone()).await["result"],
        "ok",
        "un'altra lista: passa"
    );
    assert_eq!(
        scan(&gate, elsewhere.clone()).await["result"],
        "not_this_list"
    );
    assert_eq!(
        scan(&gate, "NONESISTE123".into()).await["result"],
        "unknown"
    );
    // la giornata italiana, non quella UTC: fra mezzanotte e l'una un turno di oggi è ancora ieri in UTC
    let midnight = |d: chrono::NaiveDate| {
        d.and_hms_opt(0, 0, 0)
            .unwrap()
            .and_local_timezone(chrono_tz::Europe::Rome)
            .single()
            .unwrap()
            .with_timezone(&chrono::Utc)
            .to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    };
    let day = format!(
        "/api/bookings?from={}&to={}",
        midnight(today),
        midnight(today + chrono::Duration::days(1))
    );
    let listed = ok(call(&ctx, &c, "GET", &day, None).await);
    let entered = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["id"] == mario_id.as_str())
        .unwrap();
    assert!(entered["checked_in_at"].is_string(), "risulta entrata");

    // il volontario: un codice che apre solo la sua lista, finché non si revoca
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/checkin-lists/{gate}/accesses"),
        Some(
            json!({"label": "Marco al cancello", "valid_until": now + chrono::Duration::hours(6)}),
        ),
    )
    .await;
    assert_eq!(r.status, 201, "{}", r.body);
    let (access_id, access) = (
        r.body["id"].as_str().unwrap().to_owned(),
        r.body["code"].as_str().unwrap().to_owned(),
    );
    let public =
        |path: &'static str, body: Value| send(&ctx.app, "POST", &ctx.a, path, None, Some(body));
    let d = public(
        "/api/public/checkin",
        json!({"access_code": access.to_lowercase()}),
    )
    .await;
    assert_eq!(
        (
            d.body["list_name"].as_str(),
            d.body["space_name"].as_str(),
            d.body["passed"].as_i64()
        ),
        (Some("Cancello"), Some("sagra"), Some(1)),
        "{}",
        d.body
    );
    // la lista da scaricare per lavorare senza rete
    let offline = public(
        "/api/public/checkin/bookings",
        json!({"access_code": access}),
    )
    .await;
    assert_eq!(
        offline.body.as_array().unwrap().len(),
        2,
        "{}",
        offline.body
    );
    // due telefoni senza rete fanno entrare la stessa prenotazione
    let sync = |device: &str, scans: Value| {
        public(
            "/api/public/checkin/sync",
            json!({"access_code": access, "device_id": device, "scans": scans}),
        )
    };
    let now = chrono::Utc::now();
    let r = sync(
        "telefono-a",
        json!([{"code": anna, "at": now}, {"code": "NONESISTE123", "at": now}]),
    )
    .await;
    assert_eq!(
        (r.body["recorded"].as_i64(), r.body["rejected"].as_i64()),
        (Some(1), Some(1)),
        "{}",
        r.body
    );
    assert_eq!(r.body["results"], json!(["recorded", "rejected"]));
    let invalid = sync("telefono-a",json!([{"code":anna,"at":now-chrono::Duration::days(1)},{"code":anna,"at":now+chrono::Duration::hours(8)}])).await;
    assert_eq!(invalid.body["results"], json!(["rejected", "rejected"]));
    let r = sync("telefono-b", json!([{"code": anna, "at": now}])).await;
    assert_eq!(r.body["duplicates"], 1, "{}", r.body);
    let saved = ok(call(&ctx, &c, "GET", &lists, None).await);
    assert_eq!(
        (saved[0]["passed"].as_i64(), saved[0]["duplicates"].as_i64()),
        (Some(2), Some(1)),
        "{saved}"
    );

    ok_204(
        call(
            &ctx,
            &c,
            "POST",
            &format!("/api/checkin-accesses/{access_id}/revocation"),
            None,
        )
        .await,
    );
    assert_eq!(
        public("/api/public/checkin", json!({"access_code": access}))
            .await
            .status,
        401,
        "revocato"
    );
    // una lista con passaggi non si toglie
    let r = call(
        &ctx,
        &c,
        "PUT",
        &lists,
        Some(json!([{"code": "sala", "name": "Sala"}])),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "space.invalid", "{}", r.body);
}

#[laravel::test]
async fn lettore_all_ingresso_col_webhook_in_entrata(app: laravel::Application) {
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
    let all_day: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["00:00", "23:59"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    ok_204(
        call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/spaces/{space}/booking-settings"),
            Some(
                json!({"status": "published", "opening_hours": all_day, "shared_capacity": 50,
                    "booking_rules": {"slot_minutes": 15, "payment_methods": ["on_site"]}}),
            ),
        )
        .await,
    );
    let lists = format!("/api/spaces/{space}/checkin-lists");
    ok_204(
        call(
            &ctx,
            &c,
            "PUT",
            &lists,
            Some(json!([{"code": "tornello", "name": "Tornello"}])),
        )
        .await,
    );
    let list = ok(call(&ctx, &c, "GET", &lists, None).await)[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/inbound-hooks",
        Some(json!({"name": "Tornello", "action": "checkin"})),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "webhook.invalid", "senza lista");
    let made = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/inbound-hooks",
        Some(json!({"name": "Lettore del tornello", "action": "checkin", "checkin_list_id": list})),
    )
    .await);
    let url = made["url"].as_str().unwrap();
    let path = url[url.find("/api/hooks/").unwrap()..].to_owned();
    let hooks = ok(call(&ctx, &c, "GET", "/api/inbound-hooks", None).await);
    assert_eq!(hooks[0]["target"], "Museo · Tornello");
    assert!(
        !hooks.to_string().contains(&path[11..]),
        "il segreto non torna più"
    );

    let today = app::tenancy::today_offline();
    let now = chrono::Utc::now();
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={today}"),
        None,
    )
    .await);
    let Some(later) = slots.as_array().unwrap().iter().find(|s| {
        chrono::DateTime::parse_from_rfc3339(s["starts_at"].as_str().unwrap()).unwrap()
            > now + chrono::Duration::minutes(2)
    }) else {
        return;
    };
    let who = person(&ctx, &c, "Lia", "1990-01-01").await;
    let id = ok(call(&ctx, &c, "POST", "/api/bookings",
        Some(json!({"space_id": space, "person_id": who, "starts_at": later["starts_at"], "payment_method": "on_site"}))).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let code = booking_code(tenant, &id).await;

    // il lettore chiama il link col codice letto: lo stato HTTP dice tutto
    let get = |q: String| {
        let (app, slug, url) = (ctx.app.clone(), ctx.a.clone(), format!("{path}?code={q}"));
        async move { send(&app, "GET", &slug, &url, None, None).await }
    };
    let r = get(code.clone()).await;
    assert_eq!(
        (r.status.as_u16(), r.body["result"].as_str()),
        (200, Some("ok")),
        "{}",
        r.body
    );
    assert_eq!(get(code.clone()).await.status.as_u16(), 409, "già entrata");
    assert_eq!(get("NONESISTE123".into()).await.status.as_u16(), 404);
    // col codice nel corpo, come testo
    let mut req = axum::http::Request::post(path.clone())
        .header(
            axum::http::header::HOST,
            format!("{}.localhost:5173", ctx.a),
        )
        .body(axum::body::Body::from(code.clone()))
        .unwrap();
    req.headers_mut()
        .insert("content-type", "text/plain".parse().unwrap());
    let res = tower::ServiceExt::oneshot(ctx.app.clone(), req)
        .await
        .unwrap();
    assert_eq!(res.status().as_u16(), 409);
    // da un altro ente lo stesso link non apre nulla
    let other = send(
        &ctx.app,
        "GET",
        &ctx.b,
        &format!("{path}?code={code}"),
        None,
        None,
    )
    .await;
    assert_eq!(other.status.as_u16(), 404);
    // disattivato non fa più nulla
    let hook = made["id"].as_str().unwrap();
    ok_204(
        call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/inbound-hooks/{hook}"),
            Some(json!({"active": false})),
        )
        .await,
    );
    assert_eq!(get(code.clone()).await.status.as_u16(), 404);
    let hooks = ok(call(&ctx, &c, "GET", "/api/inbound-hooks", None).await);
    assert_eq!(
        hooks[0]["uses"], 4,
        "tre chiamate col codice nel link e una nel corpo"
    );
}

#[laravel::test]
async fn nascosto_posti_per_tariffa_e_un_codice_a_testa(app: laravel::Application) {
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
        Some(json!({"section_id": unit, "code": "concerto", "name": "Concerto"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/price-lists",
        Some(json!({"code": "concerto", "name": "Concerto",
        "items": [{"code": "intero", "label": "Intero", "amount_cents": 1500},
                  {"code": "vip", "label": "VIP", "amount_cents": 5000, "capacity": 2}]})),
    )
    .await);
    let all_day: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["00:00", "23:59"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let path = format!("/api/spaces/{space}/booking-settings");
    ok_204(call(&ctx, &c, "PUT", &path, Some(json!({"status": "hidden", "kind": "event", "access": "public",
        "opening_hours": all_day, "shared_capacity": 100, "price_list": "concerto", "codes_per_person": true,
        "booking_rules": {"slot_minutes": 15, "payment_methods": ["on_site"]}}))).await);

    // nascosto: non compare negli elenchi, ma col link diretto sì
    let public = |q: &str| {
        let (app, slug, q) = (ctx.app.clone(), ctx.a.clone(), q.to_owned());
        async move {
            send(
                &app,
                "GET",
                &slug,
                &format!("/api/public/bookable-spaces{q}"),
                None,
                None,
            )
            .await
            .body
        }
    };
    assert!(
        public("")
            .await
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["id"] != space.as_str()),
        "non in elenco"
    );
    assert_eq!(
        public("?space=concerto").await.as_array().unwrap().len(),
        1,
        "col link diretto"
    );
    let office = ok(call(&ctx, &c, "GET", "/api/bookable-spaces", None).await);
    assert!(
        office
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["id"] == space.as_str()),
        "la segreteria lo vede"
    );
    let portal = ok(call(&ctx, &c, "GET", "/api/bookable-spaces?portal=true", None).await);
    assert!(
        portal
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["id"] != space.as_str()),
        "dal portale non lo vede neanche la segreteria"
    );
    let linked = ok(call(
        &ctx,
        &c,
        "GET",
        "/api/bookable-spaces?portal=true&space=concerto",
        None,
    )
    .await);
    assert_eq!(
        linked.as_array().unwrap().len(),
        1,
        "dal portale col link diretto"
    );

    // posti per tariffa: due VIP per turno, oltre ai 100 posti
    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    let at = slots[40]["starts_at"].clone();
    let book = |tickets: Value, first: &'static str| {
        let (app, slug, space, at) = (ctx.app.clone(), ctx.a.clone(), space.clone(), at.clone());
        async move {
            send(&app, "POST", &slug, "/api/public/bookings", None,
                Some(json!({"space_id": space, "starts_at": at, "first_name": first, "last_name": "Musica",
                            "email": format!("{}@example.org", first.to_lowercase()), "payment_method": "on_site",
                            "tickets": tickets}))).await
        }
    };
    let r = book(json!([{"code": "vip", "quantity": 3}]), "Troppi").await;
    assert_eq!(
        r.body["error"]["code"], "space.invalid",
        "più dei posti VIP"
    );
    let made = book(
        json!([{"code": "vip", "quantity": 2}, {"code": "intero", "quantity": 1}]),
        "Ada",
    )
    .await;
    assert_eq!(made.status, 201, "{}", made.body);
    let after = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    assert_eq!(after[40]["prices"][1]["left"], 0, "VIP esauriti");
    assert_eq!(
        after[40]["prices"][0]["left"],
        Value::Null,
        "l'intero non ha limite"
    );
    let r = book(json!([{"code": "vip", "quantity": 1}]), "Bea").await;
    assert_eq!(r.body["error"]["code"], "space.invalid", "{}", r.body);
    assert_eq!(
        book(json!([{"code": "intero", "quantity": 2}]), "Ciro")
            .await
            .status,
        201
    );

    // un codice a testa: la pagina del link ne mostra tre
    let (code, f) = (
        made.body["code"].as_str().unwrap().to_owned(),
        made.body["signature"].as_str().unwrap().to_owned(),
    );
    let shown = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!("/api/public/bookings/{code}?f={f}"),
        None,
        None,
    )
    .await
    .body;
    assert_eq!(shown["passes"].as_array().unwrap().len(), 3, "{shown}");

    // all'ingresso, oggi: ognuno col suo codice, poi il codice della prenotazione fa passare gli altri
    let now = chrono::Utc::now();
    let today = app::tenancy::today_offline();
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={today}"),
        None,
    )
    .await);
    let Some(later) = slots.as_array().unwrap().iter().find(|s| {
        chrono::DateTime::parse_from_rfc3339(s["starts_at"].as_str().unwrap()).unwrap()
            > now + chrono::Duration::minutes(2)
    }) else {
        return;
    };
    let tonight = send(&ctx.app, "POST", &ctx.a, "/api/public/bookings", None,
        Some(json!({"space_id": space, "starts_at": later["starts_at"], "first_name": "Dario", "last_name": "Musica",
                    "email": "dario@example.org", "payment_method": "on_site",
                    "tickets": [{"code": "intero", "quantity": 3}]}))).await;
    assert_eq!(tonight.status, 201, "{}", tonight.body);
    let (group, f) = (
        tonight.body["code"].as_str().unwrap().to_owned(),
        tonight.body["signature"].as_str().unwrap().to_owned(),
    );
    let shown = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!("/api/public/bookings/{group}?f={f}"),
        None,
        None,
    )
    .await
    .body;
    let first_pass = shown["passes"][0]["code"].as_str().unwrap().to_owned();
    let lists = format!("/api/spaces/{space}/checkin-lists");
    ok_204(
        call(
            &ctx,
            &c,
            "PUT",
            &lists,
            Some(json!([{"code": "porta", "name": "Porta"}])),
        )
        .await,
    );
    let list = ok(call(&ctx, &c, "GET", &lists, None).await)[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let scan = |code: String| {
        let (ctx, c, path) = (&ctx, c.clone(), format!("/api/checkin-lists/{list}/scan"));
        async move { ok(call(ctx, &c, "POST", &path, Some(json!({"code": code}))).await) }
    };
    let one = scan(first_pass.clone()).await;
    assert_eq!(
        (
            one["result"].as_str(),
            one["people"].as_i64(),
            one["entered"].as_i64()
        ),
        (Some("ok"), Some(1), Some(1))
    );
    assert_eq!(scan(first_pass).await["result"], "already");
    let rest = scan(group.clone()).await;
    assert_eq!(
        (rest["result"].as_str(), rest["entered"].as_i64()),
        (Some("ok"), Some(3)),
        "gli altri due"
    );
    assert_eq!(scan(group).await["result"], "already");
}

/// Nella notte del cambio d'ora i turni durano i loro minuti e l'ora che non esiste non c'è.
#[laravel::test]
async fn turni_nei_giorni_del_cambio_d_ora(app: laravel::Application) {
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
        Some(json!({"section_id": unit, "code": "notte", "name": "Sala prove"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let all_day: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["00:00", "23:59"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    ok_204(
        call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/spaces/{space}/booking-settings"),
            Some(json!({"status": "published", "opening_hours": all_day,
            "booking_rules": {"slot_minutes": 60}})),
        )
        .await,
    );
    let at = |s: &Value| chrono::DateTime::parse_from_rfc3339(s.as_str().unwrap()).unwrap();
    let slots_of = |day: &'static str| {
        let (ctx, c, space) = (&ctx, c.clone(), space.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "GET",
                &format!("/api/spaces/{space}/slots?day={day}"),
                None,
            )
            .await)
            .as_array()
            .unwrap()
            .clone()
        }
    };
    let normal = slots_of("2027-03-21").await.len();
    // a marzo manca l'ora dalle 2 alle 3; a ottobre l'ora che si ripete non diventa un turno in più
    for (day, count) in [("2027-03-28", normal - 1), ("2026-10-25", normal)] {
        let slots = slots_of(day).await;
        assert_eq!(slots.len(), count, "{day}");
        for s in slots {
            assert_eq!(
                (at(&s["ends_at"]) - at(&s["starts_at"])).num_minutes(),
                60,
                "{day}: {s}"
            );
        }
    }
}

/// Tag e giorni delle tariffe sono array jsonb: si salvano, si rileggono, la tariffa segue il
/// giorno e la lista delle prenotazioni si filtra per tag.
#[laravel::test]
async fn tag_e_giorni_delle_tariffe_come_array_jsonb(app: laravel::Application) {
    use chrono::Datelike;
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
        Some(json!({"section_id": unit, "code": "sala-tag", "name": "Sala"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let every_day: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["08:00", "22:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let path = format!("/api/spaces/{space}/booking-settings");
    let r = call(&ctx, &c, "PUT", &path, Some(json!({
        "status": "published", "opening_hours": every_day, "tags": ["coperto", " prove ", "coperto"],
        "rates": [{"code": "feriale", "label": "Feriale", "pricing_mode": "per_slot", "amount_cents": 1000,
                   "days": ["mo", "tu", "we", "th", "fr"]},
                  {"code": "festivo", "label": "Festivo", "pricing_mode": "per_slot", "amount_cents": 2000,
                   "days": ["sa", "su"]}]}))).await;
    assert_eq!(r.status, 204, "{}", r.body);
    let settings = ok(call(&ctx, &c, "GET", &path, None).await);
    assert_eq!(settings["tags"], json!(["coperto", "prove"]));
    assert_eq!(settings["rates"][1]["days"], json!(["sa", "su"]));
    let spaces = ok(call(&ctx, &c, "GET", "/api/spaces", None).await);
    assert_eq!(spaces[0]["tags"], json!(["coperto", "prove"]));
    let bookable = ok(call(&ctx, &c, "GET", "/api/bookable-spaces", None).await);
    assert_eq!(bookable[0]["tags"], json!(["coperto", "prove"]));

    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    let at = slots[0]["starts_at"].as_str().unwrap().to_owned();
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    let made = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(json!({
        "space_id": space, "person_id": ada, "starts_at": at, "party_size": 1})),
    )
    .await);
    let expected = if tomorrow.weekday().number_from_monday() >= 6 {
        2000
    } else {
        1000
    };
    assert_eq!(
        made["amount_cents"], expected,
        "la tariffa segue il giorno: {made}"
    );
    let id = made["id"].as_str().unwrap();
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/bookings/{id}"),
        Some(json!({
        "party_size": 1, "tags": ["torneo"]})),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let window = "from=2020-01-01T00:00:00Z&to=2099-01-01T00:00:00Z";
    let by = |tag: &'static str| {
        let (ctx, c, window) = (&ctx, &c, &window);
        async move {
            ok(call(
                ctx,
                c,
                "GET",
                &format!("/api/bookings?{window}&tag={tag}"),
                None,
            )
            .await)
        }
    };
    assert_eq!(
        by("torneo").await.as_array().unwrap().len(),
        1,
        "tag della prenotazione"
    );
    assert_eq!(
        by("prove").await.as_array().unwrap().len(),
        1,
        "tag dello spazio"
    );
    assert_eq!(by("altro").await.as_array().unwrap().len(), 0);
}

/// Evento a date singole: un giorno intero e una sera con l'orario, i giorni prenotabili coi
/// posti rimasti, il giorno intero che copre il giorno italiano, il pieno, la lista d'attesa, il
/// giorno chiuso rifiutato e l'evento a una data sola.
#[laravel::test]
async fn evento_a_date_singole(app: laravel::Application) {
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
        Some(json!({"section_id": unit, "code": "sagra", "name": "Sagra"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let today = app::tenancy::today_offline();
    let day = |n: i64| today + chrono::Duration::days(n);
    // una data: la stessa fascia in ogni giorno della settimana, solo in quel giorno
    let date = |n: i64, band: Value| {
        let hours: serde_json::Map<_, _> = ["mo", "tu", "we", "th", "fr", "sa", "su"]
            .iter()
            .map(|d| (d.to_string(), json!([band.clone()])))
            .collect();
        json!({"code": format!("data-{}", day(n)), "name": day(n).to_string(), "kind": "open",
               "starts_on": day(n), "ends_on": day(n), "hours": hours})
    };
    let path = format!("/api/spaces/{space}/booking-settings");
    let mut settings = json!({"status": "published", "kind": "event", "access": "public",
        "opening_hours": {}, "shared_capacity": 100,
        "booking_rules": {"advance_days": 60, "payment_methods": ["on_site"], "waitlist": true},
        "periods": [date(5, json!({"all_day": true, "capacity": 2})),
                    date(9, json!({"from": "20:30", "to": "22:30", "minutes": 120}))]});
    ok_204(call(&ctx, &c, "PUT", &path, Some(settings.clone())).await);
    let mut mixed = settings.clone();
    mixed["periods"][0]["hours"]["mo"] =
        json!([{"all_day": true}, {"from": "20:00", "to": "21:00"}]);
    assert_eq!(
        call(&ctx, &c, "PUT", &path, Some(mixed)).await.body["error"]["code"],
        "space.invalid",
        "il giorno intero sta da solo"
    );

    let public = |method: &'static str, path: String, body: Option<Value>| {
        let (app, slug) = (ctx.app.clone(), ctx.a.clone());
        async move { send(&app, method, &slug, &path, None, body).await }
    };
    let days = public("GET", format!("/api/public/spaces/{space}/days"), None)
        .await
        .body;
    assert_eq!(days.as_array().unwrap().len(), 2, "{days}");
    assert_eq!(days[0]["day"], json!(day(5)));
    assert_eq!(
        (
            days[0]["all_day"].as_bool(),
            days[0]["free"].as_i64(),
            days[0]["places_left"].as_i64()
        ),
        (Some(true), Some(1), Some(2))
    );
    assert_eq!(
        (days[1]["day"].clone(), days[1]["all_day"].as_bool()),
        (json!(day(9)), Some(false))
    );
    let window = public(
        "GET",
        format!(
            "/api/public/spaces/{space}/days?from={}&to={}",
            day(6),
            day(8)
        ),
        None,
    )
    .await
    .body;
    assert_eq!(window, json!([]), "fra le date niente");

    // il giorno intero va dalla mezzanotte alla mezzanotte italiana
    let slots = public(
        "GET",
        format!("/api/public/spaces/{space}/slots?day={}", day(5)),
        None,
    )
    .await
    .body;
    assert_eq!(slots.as_array().unwrap().len(), 1, "{slots}");
    assert_eq!(slots[0]["all_day"], json!(true));
    let rome = |v: &Value| {
        chrono::DateTime::parse_from_rfc3339(v.as_str().unwrap())
            .unwrap()
            .with_timezone(&chrono_tz::Europe::Rome)
            .naive_local()
    };
    let midnight = |n: i64| day(n).and_time(chrono::NaiveTime::MIN);
    assert_eq!(
        (rome(&slots[0]["starts_at"]), rome(&slots[0]["ends_at"])),
        (midnight(5), midnight(6))
    );

    let book = |at: Value, party: i32, waitlist: bool| {
        let space = space.clone();
        public(
            "POST",
            "/api/public/bookings".into(),
            Some(
                json!({"space_id": space, "starts_at": at, "party_size": party,
                "waitlist": waitlist, "payment_method": "on_site",
                "first_name": "Lia", "last_name": "Neri", "email": "lia@example.org"}),
            ),
        )
    };
    let made = book(slots[0]["starts_at"].clone(), 2, false).await;
    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(rome(&made.body["ends_at"]), midnight(6));
    let days = public("GET", format!("/api/public/spaces/{space}/days"), None)
        .await
        .body;
    assert_eq!(
        (days[0]["free"].as_i64(), days[0]["places_left"].as_i64()),
        (Some(0), Some(0)),
        "pieno"
    );
    assert_eq!(
        book(slots[0]["starts_at"].clone(), 1, false).await.body["error"]["code"],
        "space.busy"
    );
    let queued = book(slots[0]["starts_at"].clone(), 1, true).await;
    assert_eq!(queued.body["status"], "waitlist", "{}", queued.body);

    // un giorno senza data non si prenota
    let closed = chrono::TimeZone::from_local_datetime(&chrono_tz::Europe::Rome, &midnight(6))
        .unwrap()
        .with_timezone(&chrono::Utc);
    let refused = book(json!(closed), 1, false).await;
    assert_eq!(
        refused.body["error"]["code"], "space.invalid",
        "{}",
        refused.body
    );

    // l'evento a una data sola
    settings["periods"] = json!([date(
        9,
        json!({"from": "20:30", "to": "22:30", "minutes": 120})
    )]);
    ok_204(call(&ctx, &c, "PUT", &path, Some(settings)).await);
    let days = ok(call(&ctx, &c, "GET", &format!("/api/spaces/{space}/days"), None).await);
    assert_eq!(days.as_array().unwrap().len(), 1, "{days}");
    assert_eq!(
        (days[0]["slots"].as_i64(), days[0]["places_left"].as_i64()),
        (Some(1), Some(100))
    );
}

/// Esclusiva o coi posti: l'evento prende prenotazioni finché non è pieno, la sala esclusiva una
/// per turno; le prenotazioni aperte per persona valgono per chi prenota, non per la segreteria.
#[laravel::test]
async fn posti_dell_evento_sala_esclusiva_e_limite_per_persona(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let new_space = |code: &'static str| {
        let (ctx, c, unit) = (&ctx, c.clone(), unit.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                "/api/spaces",
                Some(json!({"section_id": unit, "code": code, "name": code})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let (event, room) = (new_space("concerto").await, new_space("sala").await);
    let evenings: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["20:00", "22:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let settings = |shared: Value, max: Value| {
        json!({"status": "published", "access": "public", "opening_hours": evenings, "shared_capacity": shared,
               "booking_rules": {"slot_minutes": 120, "payment_methods": ["on_site"], "max_per_person": max}})
    };
    for (space, shared, max) in [
        (&event, json!(3), json!(1)),
        (&room, json!(null), json!(null)),
    ] {
        ok_204(
            call(
                &ctx,
                &c,
                "PUT",
                &format!("/api/spaces/{space}/booking-settings"),
                Some(settings(shared, max)),
            )
            .await,
        );
    }
    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let start = |space: String| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "GET",
                &format!("/api/spaces/{space}/slots?day={tomorrow}"),
                None,
            )
            .await)[0]["starts_at"]
                .clone()
        }
    };
    let public = |space: &str, at: &Value, email: &str| {
        let body = json!({"space_id": space, "starts_at": at, "payment_method": "on_site",
            "first_name": "Lia", "last_name": "Neri", "email": email});
        let (app, slug) = (ctx.app.clone(), ctx.a.clone());
        async move {
            send(
                &app,
                "POST",
                &slug,
                "/api/public/bookings",
                None,
                Some(body),
            )
            .await
        }
    };

    // l'evento: tre posti, una prenotazione a testa per chi prenota da sé
    let at = start(event.clone()).await;
    assert_eq!(public(&event, &at, "a@example.org").await.status, 201);
    let again = public(&event, &at, "a@example.org").await;
    assert_eq!(
        again.body["error"]["code"], "space.invalid",
        "{}",
        again.body
    );
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    let staff =
        json!({"space_id": event, "person_id": ada, "starts_at": at, "payment_method": "on_site"});
    for _ in 0..2 {
        ok(call(&ctx, &c, "POST", "/api/bookings", Some(staff.clone())).await);
    }
    assert_eq!(
        public(&event, &at, "b@example.org").await.body["error"]["code"],
        "space.busy",
        "pieno"
    );

    // la sala esclusiva: una sola prenotazione per turno
    let at = start(room.clone()).await;
    assert_eq!(public(&room, &at, "c@example.org").await.status, 201);
    assert_eq!(
        public(&room, &at, "d@example.org").await.body["error"]["code"],
        "space.busy"
    );
}

/// La segreteria porta una prenotazione in qualunque stato, anche riaprendo un'annullata; oltre la
/// capienza lo deve confermare; il registro tiene i passaggi.
#[laravel::test]
async fn stati_liberi_per_la_segreteria_e_oltre_la_capienza(app: laravel::Application) {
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
    ok_204(
        call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/spaces/{space}/booking-settings"),
            Some(json!({"status": "published", "opening_hours": mornings, "shared_capacity": 1,
                "booking_rules": {"slot_minutes": 180, "payment_methods": ["on_site"]},
                "rates": [{"code": "posto", "label": "Posto", "pricing_mode": "per_person", "amount_cents": 500}]})),
        )
        .await,
    );
    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let at = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await)[0]["starts_at"]
        .clone();
    let book = |name: &'static str| {
        let (ctx, c, space, at) = (&ctx, c.clone(), space.clone(), at.clone());
        async move {
            let who = person(ctx, &c, name, "1990-01-01").await;
            ok(call(ctx, &c, "POST", "/api/bookings",
                Some(json!({"space_id": space, "person_id": who, "starts_at": at, "payment_method": "on_site"}))).await)
        }
    };
    let status = |id: &Value, to: &str, over: bool| {
        let (ctx, c) = (&ctx, c.clone());
        let path = format!("/api/bookings/{}/status", id.as_str().unwrap());
        let body = json!({"status": to, "allow_over_capacity": over});
        async move { call(ctx, &c, "POST", &path, Some(body)).await }
    };
    let get = |id: &Value| {
        let (ctx, c) = (&ctx, c.clone());
        let path = format!("/api/bookings/{}", id.as_str().unwrap());
        async move { ok(call(ctx, &c, "GET", &path, None).await) }
    };

    let ada = book("Ada").await;
    // non si è presentata, poi annullata: da ogni stato a ogni stato
    ok_204(status(&ada["id"], "no_show", false).await);
    ok_204(status(&ada["id"], "cancelled", false).await);
    assert_eq!(get(&ada["id"]).await["due_cents"], 0, "addebito annullato");
    let bea = book("Bea").await;
    // riaprirla supera il posto che c'è: va confermato
    let full = status(&ada["id"], "confirmed", false).await;
    assert_eq!(
        (full.status.as_u16(), full.body["error"]["code"].as_str()),
        (409, Some("booking.over_capacity"))
    );
    assert_eq!(
        get(&ada["id"]).await["status"],
        "cancelled",
        "niente a metà"
    );
    ok_204(status(&ada["id"], "confirmed", true).await);
    let back = get(&ada["id"]).await;
    assert_eq!(
        (back["status"].as_str(), back["due_cents"].as_i64()),
        (Some("confirmed"), Some(500)),
        "riaperta e di nuovo da pagare"
    );
    // in lista d'attesa e di nuovo dentro, sempre oltre la capienza
    ok_204(status(&bea["id"], "waitlist", false).await);
    ok_204(status(&bea["id"], "pending", true).await);
    assert_eq!(
        status(&bea["id"], "held", false).await.body["error"]["code"],
        "space.invalid"
    );

    let log = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/bookings/{}/activity", ada["id"].as_str().unwrap()),
        None,
    )
    .await);
    let seen: Vec<&str> = log
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["entity"] == "booking")
        .flat_map(|e| e["changes"].as_array().unwrap())
        .filter(|ch| ch["field"] == "status")
        .filter_map(|ch| ch["after"].as_str())
        .collect();
    assert_eq!(
        seen,
        ["confirmed", "cancelled", "no_show", "confirmed"],
        "{log}"
    );
}

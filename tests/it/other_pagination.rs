//! Prenotazioni, pratiche, incarichi e registro a pagine: totale e pagine, filtri e ordine
//! dall'API, valori che non si leggono (400), le scelte dei filtri e l'altro ente che non vede.

use crate::common::{Ctx, login, send, setup};
use crate::offers::{call, ok, person, structure};
use serde_json::{Value, json};

async fn get(ctx: &Ctx, c: &str, path: &str) -> crate::common::Resp {
    call(ctx, c, "GET", path, None).await
}

/// Il campo `key` delle righe della pagina, in ordine.
fn col<'a>(page: &'a Value, key: &str) -> Vec<&'a str> {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r[key].as_str().unwrap())
        .collect()
}

fn id(v: Value) -> String {
    v["id"].as_str().unwrap().to_owned()
}

async fn anna(ctx: &Ctx) -> String {
    login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap()
}

/// Il totale che vede l'altro ente sullo stesso indirizzo.
async fn other_total(ctx: &Ctx, path: &str) -> Value {
    let b = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let r = send(&ctx.app, "GET", &ctx.b, path, Some(&b), None).await;
    assert!(r.status.is_success(), "{} {}", r.status, r.body);
    r.body["total"].clone()
}

#[laravel::test]
async fn pratiche_a_pagine(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    structure(&ctx, &c).await;
    let entity = ok(get(&ctx, &c, "/api/structure").await)["legal_entities"][0]["id"].clone();
    let types = ok(get(&ctx, &c, "/api/practice-types").await);
    let kind = |code: &str| {
        types
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["code"] == code)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let comune = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Comune di Sona", "kind": "comune"})),
    )
    .await));
    for (title, code, party, amount, due) in [
        (
            "Contributo corsi",
            "public_grant",
            Some(&comune),
            120_000,
            "2026-03-01",
        ),
        ("Sponsor maglie", "sponsorship", None, 80_000, "2026-05-01"),
        (
            "Contributo sagra",
            "public_grant",
            Some(&comune),
            30_000,
            "2026-09-01",
        ),
    ] {
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/practices",
            Some(json!({"practice_type_id": kind(code),
            "legal_entity_id": entity, "party_id": party, "title": title, "amount_cents": amount,
            "due_on": due})),
        )
        .await);
    }
    let list = |q: &str| {
        let (ctx, c, path) = (&ctx, c.clone(), format!("/api/practices?{q}"));
        async move { ok(get(ctx, &c, &path).await) }
    };

    // senza filtri: tutte, le aperte per scadenza
    let all = list("").await;
    assert_eq!(
        (col(&all, "title"), all["total"].as_i64()),
        (
            vec!["Contributo corsi", "Sponsor maglie", "Contributo sagra"],
            Some(3)
        )
    );
    assert_eq!(all["types"].as_array().unwrap().len(), 2);
    assert!(
        all["states"]
            .as_array()
            .unwrap()
            .contains(&json!("applied"))
    );
    let second = list("per_page=2&page=2").await;
    assert_eq!(
        (col(&second, "title"), second["total"].as_i64()),
        (vec!["Contributo sagra"], Some(3))
    );
    let past = list("page=9").await;
    assert_eq!(
        (
            past["items"].as_array().unwrap().len(),
            past["total"].as_i64()
        ),
        (0, Some(3)),
        "oltre la fine il totale resta"
    );

    // filtri
    let titles = |p: Value| {
        col(&p, "title")
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert_eq!(titles(list("public_grant=false").await), ["Sponsor maglie"]);
    assert_eq!(
        titles(list(&format!("practice_type_id={}", kind("public_grant"))).await).len(),
        2
    );
    assert_eq!(
        titles(list(&format!("party_id={comune}&q=sagra")).await),
        ["Contributo sagra"]
    );
    assert_eq!(
        titles(list("amount_min=50000&amount_max=100000").await),
        ["Sponsor maglie"]
    );
    assert_eq!(
        titles(list("due_from=2026-04-01&due_to=2026-12-31&sort=-title").await),
        ["Sponsor maglie", "Contributo sagra"]
    );
    assert_eq!(
        titles(list("sort=-amount").await),
        ["Contributo corsi", "Sponsor maglie", "Contributo sagra"]
    );
    assert_eq!(list("state=signed").await["total"], 0);

    // valori che non si leggono
    for bad in [
        "sort=nome",
        "public_grant=forse",
        "party_id=uno",
        "due_from=ieri",
    ] {
        let r = get(&ctx, &c, &format!("/api/practices?{bad}")).await;
        assert_eq!(r.status, 400, "{bad}: {}", r.body);
    }
    // l'altro ente non le vede
    assert_eq!(other_total(&ctx, "/api/practices").await, 0);
}

#[laravel::test]
async fn incarichi_a_pagine(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let (unit, _) = structure(&ctx, &c).await;
    for (name, role, class, from, to) in [
        ("Marco", "coach", "sport_work", "2026-01-01", None),
        (
            "Sara",
            "assistant",
            "volunteer",
            "2025-01-01",
            Some("2025-06-30"),
        ),
        ("Luca", "coach", "occasional", "2026-02-01", None),
    ] {
        let p = person(&ctx, &c, name, "1990-01-01").await;
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/engagements",
            Some(json!({"person_id": p, "section_id": unit,
            "classification": class, "role": role, "valid_from": from, "valid_to": to})),
        )
        .await);
    }
    let list = |q: &str| {
        let (ctx, c, path) = (&ctx, c.clone(), format!("/api/engagements?{q}"));
        async move { ok(get(ctx, &c, &path).await) }
    };

    // senza ordine: quelli in corso per primi, per nome
    let all = list("").await;
    assert_eq!(
        (col(&all, "person_name"), all["total"].as_i64()),
        (vec!["Luca Grest", "Marco Grest", "Sara Grest"], Some(3))
    );
    assert_eq!(all["sections"][0]["id"], unit.as_str());
    assert_eq!(
        col(&list("per_page=1&page=3&sort=-person").await, "person_name"),
        ["Luca Grest"]
    );
    assert_eq!(
        col(&list("relation=ended").await, "person_name"),
        ["Sara Grest"]
    );
    assert_eq!(list("relation=current&role=coach").await["total"], 2);
    assert_eq!(
        col(&list("classification=volunteer").await, "person_name"),
        ["Sara Grest"]
    );
    assert_eq!(list("letter=todo").await["total"], 3);
    assert_eq!(list("letter=read").await["total"], 0);
    assert_eq!(
        col(
            &list(&format!("section_id={unit}&q=mar")).await,
            "person_name"
        ),
        ["Marco Grest"]
    );
    assert_eq!(
        col(&list("sort=-from").await, "person_name"),
        ["Luca Grest", "Marco Grest", "Sara Grest"]
    );

    for bad in ["relation=boh", "letter=letta", "sort=nome", "section_id=x"] {
        let r = get(&ctx, &c, &format!("/api/engagements?{bad}")).await;
        assert_eq!(r.status, 400, "{bad}: {}", r.body);
    }
    assert_eq!(other_total(&ctx, "/api/engagements").await, 0);
}

#[laravel::test]
async fn prenotazioni_a_pagine(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let (unit, _) = structure(&ctx, &c).await;
    let space = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/spaces",
        Some(json!({"section_id": unit, "code": "campo-1", "name": "Campo 1"})),
    )
    .await));
    let every_day: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["08:00", "22:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/spaces/{space}/booking-settings"),
        Some(json!({
        "status": "published", "kind": "court", "tags": ["estate"], "opening_hours": every_day})),
    )
    .await);
    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots = ok(get(
        &ctx,
        &c,
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
    )
    .await);
    let mut bookings = vec![];
    for (i, name) in ["Ada", "Bea", "Carlo"].into_iter().enumerate() {
        let p = person(&ctx, &c, name, "1990-01-01").await;
        bookings.push(id(ok(call(
            &ctx,
            &c,
            "POST",
            "/api/bookings",
            Some(json!({"space_id": space,
            "person_id": p, "starts_at": slots[i]["starts_at"], "party_size": 1})),
        )
        .await)));
    }
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/bookings/{}/cancellation", bookings[2]),
        Some(json!({"reason": "Pioggia"})),
    )
    .await);
    let after = tomorrow + chrono::Duration::days(1);
    let window = format!("from={tomorrow}T00:00:00Z&to={after}T00:00:00Z");
    let list = |q: &str| {
        let (ctx, c, path) = (&ctx, c.clone(), format!("/api/bookings/paged?{window}&{q}"));
        async move { ok(get(ctx, &c, &path).await) }
    };

    // senza filtri: le attive, per ora
    let all = list("").await;
    assert_eq!(
        (col(&all, "person_name"), all["total"].as_i64()),
        (vec!["Ada Grest", "Bea Grest"], Some(2))
    );
    assert_eq!(
        (all["kinds"].clone(), all["tags"].clone()),
        (json!(["court"]), json!(["estate"]))
    );
    // i suggerimenti dei tag: gli stessi, senza periodo
    assert_eq!(
        ok(get(&ctx, &c, "/api/booking-tags").await),
        json!(["estate"])
    );
    assert_eq!(
        col(&list("status=closed").await, "person_name"),
        ["Carlo Grest"]
    );
    let page = list("status=all&sort=-person&per_page=2&page=2").await;
    assert_eq!(
        (col(&page, "person_name"), page["total"].as_i64()),
        (vec!["Ada Grest"], Some(3))
    );
    assert_eq!(
        col(&list("q=bea%20campo").await, "person_name"),
        ["Bea Grest"]
    );
    assert_eq!(list("q=nessuno").await["total"], 0);
    assert_eq!(
        list(&format!("space_id={space}&kind=court&tag=Estate")).await["total"],
        2
    );
    assert_eq!(list("kind=room").await["total"], 0);
    // gratis: pagate subito; nessuna entrata col codice
    assert_eq!(list("paid=true&checked_in=false").await["total"], 2);
    assert_eq!(list("paid=false").await["total"], 0);

    assert_eq!(
        list("empty=tag").await["total"],
        0,
        "lo spazio ha un tag: le sue prenotazioni non sono senza"
    );

    for bad in [
        "empty=kind",
        "status=boh",
        "sort=quando",
        "paid=forse",
        "space_id=uno",
    ] {
        let r = get(&ctx, &c, &format!("/api/bookings/paged?{window}&{bad}")).await;
        assert_eq!(r.status, 400, "{bad}: {}", r.body);
    }
    assert_eq!(get(&ctx, &c, "/api/bookings/paged").await.status, 400);
    assert_eq!(
        other_total(&ctx, &format!("/api/bookings/paged?{window}")).await,
        0
    );
}

#[laravel::test]
async fn registro_a_pagine(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = |code: &str| {
        let body = json!({"code": code, "name": code, "offer_type_id": kind, "section_id": unit,
            "status": "published", "starts_on": "2026-12-01", "ends_on": "2026-12-31"});
        let (ctx, c) = (&ctx, c.clone());
        async move { id(ok(call(ctx, &c, "POST", "/api/offers", Some(body)).await)) }
    };
    let (guitar, piano) = (offer("chitarra").await, offer("pianoforte").await);
    let mario = person(&ctx, &c, "Mario", "1980-01-01").await;
    // chitarra il martedì con Mario, pianoforte il giovedì senza insegnante: 5 + 5 a dicembre
    for (o, day, staff) in [
        (&guitar, "2026-12-01T17:00:00", Some(&mario)),
        (&piano, "2026-12-03T17:00:00", None),
    ] {
        let rule = if staff.is_some() { "TU" } else { "TH" };
        ok(call(&ctx, &c, "POST", &format!("/api/offers/{o}/schedules"), Some(json!({"dtstart": day,
            "duration_minutes": 60, "rrule": format!("FREQ=WEEKLY;BYDAY={rule}"), "staff_person_id": staff}))).await);
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{o}/occurrences/generation"),
            Some(json!({})),
        )
        .await);
    }
    let window = "from=2026-12-01T00:00:00Z&to=2027-01-01T00:00:00Z";
    let list = |q: &str| {
        let (ctx, c, path) = (
            &ctx,
            c.clone(),
            format!("/api/occurrences/paged?{window}&{q}"),
        );
        async move { ok(get(ctx, &c, &path).await) }
    };

    let all = list("").await;
    assert_eq!(all["total"], 10);
    assert_eq!(
        col(&all, "offer_name")[..3],
        ["chitarra", "pianoforte", "chitarra"]
    );
    assert_eq!(all["offers"].as_array().unwrap().len(), 2);
    assert_eq!(
        all["teachers"],
        json!([{"id": mario, "name": "Mario Grest"}])
    );
    let last = list("per_page=3&page=4").await;
    assert_eq!(
        (col(&last, "offer_name"), last["total"].as_i64()),
        (vec!["pianoforte"], Some(10))
    );

    let first = all["items"][0]["id"].as_str().unwrap().to_owned();
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/occurrences/{first}/record"),
        Some(json!({"state": "cancelled_by_staff"})),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    assert_eq!(list(&format!("offer_id={piano}")).await["total"], 5);
    assert_eq!(list(&format!("staff_person_id={mario}")).await["total"], 5);
    let recorded = list("recorded=true").await;
    assert_eq!(
        (
            recorded["total"].as_i64(),
            recorded["items"][0]["id"].as_str()
        ),
        (Some(1), Some(first.as_str()))
    );
    assert_eq!(
        list(&format!("recorded=false&offer_id={guitar}")).await["total"],
        4
    );
    // Anna non insegna: le sue sono nessuna, e nemmeno le scelte dei filtri
    let mine = list("mine=true").await;
    assert_eq!(
        (
            mine["total"].as_i64(),
            mine["offers"].as_array().map(Vec::len)
        ),
        (Some(0), Some(0))
    );

    let unassigned = list("empty=staff_person_id").await;
    assert_eq!(unassigned["total"], 5);
    assert_eq!(unassigned["items"][0]["offer_name"], "pianoforte");

    for bad in ["empty=boh", "recorded=forse", "offer_id=uno", "mine=boh"] {
        let r = get(&ctx, &c, &format!("/api/occurrences/paged?{window}&{bad}")).await;
        assert_eq!(r.status, 400, "{bad}: {}", r.body);
    }
    assert_eq!(get(&ctx, &c, "/api/occurrences/paged").await.status, 400);
    assert_eq!(
        other_total(&ctx, &format!("/api/occurrences/paged?{window}")).await,
        0
    );
}

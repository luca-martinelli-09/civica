//! Il libro soci a pagine (`/members`): pagine e totale, filtri e ordine dall'API, valori non
//! validi; il libro da stampare con gli stessi filtri, intero senza.

use crate::common::{Ctx, login, send, setup};
use serde_json::{Value, json};

async fn call(
    ctx: &Ctx,
    c: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, method, &ctx.a, path, Some(c), body).await
}

#[track_caller]
fn ok(r: crate::common::Resp) -> Value {
    assert!(r.status.is_success(), "{} {}", r.status, r.body);
    r.body
}

fn names(page: &Value) -> Vec<&str> {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["first_name"].as_str().unwrap())
        .collect()
}

#[laravel::test]
async fn libro_soci_a_pagine(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let entity = ok(call(&ctx, &c, "POST", "/api/legal-entities", Some(json!({"code": "banda",
        "name": "Banda APS", "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1}))).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kind = ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity,
        "code": "socio", "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01",
        "rollover_day": "10-01", "admission_mode": "board_resolution",
        "categories": [{"code": "ordinario", "name": "Ordinario"}, {"code": "allievo", "name": "Allievo"}]}))).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/legal-entities/{entity}/membership-status-rules"),
        Some(json!({"rules": crate::members::rules(3), "preview": false})),
    )
    .await);
    let mut ids = vec![];
    for (first, category, on) in [
        ("Ada", "ordinario", "2020-01-10"),
        ("Bruno", "allievo", "2024-05-01"),
        ("Carla", "ordinario", "2025-03-01"),
    ] {
        let person = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/persons",
            Some(json!({"first_name": first, "last_name": "Pagina"})),
        )
        .await)["id"]
            .clone();
        ids.push(
            ok(call(
                &ctx,
                &c,
                "POST",
                "/api/memberships",
                Some(json!({"legal_entity_id": entity,
            "party_id": person, "membership_type_id": kind, "category": category, "admitted_on": on,
            "admission_ref": "Delibera 1/2026"})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    let today = app::tenancy::today_offline();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/memberships/{}/periods", ids[0]),
        Some(json!({"paid_on": today})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/memberships/{}/status", ids[2]),
        Some(json!({"code": "lapsed", "reason": "Morosità", "ref": "Verbale 2/2026"})),
    )
    .await);

    let get = |q: &str| {
        let (ctx, c, path) = (&ctx, c.clone(), format!("/api/members?{q}"));
        async move { call(ctx, &c, "GET", &path, None).await }
    };
    // senza filtri: i rapporti in corso, per numero
    let all = ok(get("").await);
    assert_eq!(
        (names(&all), all["total"].as_i64()),
        (vec!["Ada", "Bruno"], Some(2))
    );
    let second = ok(get("per_page=1&page=2").await);
    assert_eq!(
        (
            names(&second),
            second["total"].as_i64(),
            second["per_page"].as_i64()
        ),
        (vec!["Bruno"], Some(2), Some(1)),
        "la seconda pagina ha il totale di tutte"
    );
    assert_eq!(
        ok(get("page=9").await)["total"].as_i64(),
        Some(2),
        "oltre la fine il totale resta"
    );
    assert_eq!(
        names(&ok(get("relation=all").await)),
        ["Ada", "Bruno", "Carla"]
    );
    assert_eq!(names(&ok(get("relation=ended").await)), ["Carla"]);
    assert_eq!(names(&ok(get("category=allievo").await)), ["Bruno"]);
    assert_eq!(
        names(&ok(get("q=pagina%20carla&relation=all").await)),
        ["Carla"]
    );
    assert_eq!(
        names(&ok(get("q=2").await)),
        ["Bruno"],
        "il numero socio si cerca"
    );
    assert_eq!(names(&ok(get("fee_paid=true").await)), ["Ada"]);
    assert_eq!(names(&ok(get("fee_paid=false").await)), ["Bruno"]);
    assert_eq!(
        names(&ok(get("admitted_from=2024-01-01&relation=all").await)),
        ["Bruno", "Carla"]
    );
    assert_eq!(names(&ok(get("admitted_to=2021-12-31").await)), ["Ada"]);
    assert_eq!(
        names(&ok(get(&format!("covered_from={today}")).await)),
        ["Ada"]
    );
    let status = ok(get("").await)["items"][0]["status_code"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(names(&ok(get(&format!("status={status}")).await)), ["Ada"]);
    assert_eq!(names(&ok(get("sort=-name").await)), ["Bruno", "Ada"]);
    assert_eq!(
        names(&ok(get("sort=-number&relation=all").await)),
        ["Carla", "Bruno", "Ada"]
    );
    let unset = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["status_code"].is_null())
        .count();
    assert_eq!(names(&ok(get("empty=status").await)).len(), unset);
    for bad in [
        "empty=category",
        "sort=eta",
        "relation=boh",
        "fee_paid=forse",
        "admitted_from=ieri",
    ] {
        assert_eq!(get(bad).await.status, 400, "{bad}");
    }

    // il libro da stampare: intero (anche i cessati) senza filtri, i filtrati con i filtri
    let book = |q: &str| {
        let (ctx, c) = (&ctx, c.clone());
        let path = format!("/api/memberships/book?legal_entity_id={entity}&format=csv{q}");
        async move { String::from_utf8(call(ctx, &c, "GET", &path, None).await.raw).unwrap() }
    };
    let whole = book("").await;
    assert!(
        ["Ada", "Bruno", "Carla"].iter().all(|n| whole.contains(n)),
        "{whole}"
    );
    let some = book("&category=ordinario&relation=active").await;
    assert!(
        some.contains("Ada") && !some.contains("Bruno") && !some.contains("Carla"),
        "{some}"
    );
}

#[laravel::test]
async fn tessere_a_pagine(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let body = ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/affiliation-bodies",
        Some(json!({"code": "anbima", "name": "ANBIMA", "kind": "national_network"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for (first, kind, from, to) in [
        ("Ada", "musicante", "2020-01-01", "2020-12-31"),
        ("Bruno", "allievo", "2020-01-01", "2099-12-31"),
        ("Carla", "musicante", "2098-01-01", "2099-12-31"),
    ] {
        let person = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/persons",
            Some(json!({"first_name": first, "last_name": "Tessera"})),
        )
        .await)["id"]
            .clone();
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/cards",
            Some(json!({"person_ids": [person],
            "affiliation_body_id": body, "card_type": kind, "valid_from": from, "valid_to": to,
            "card_number": if first == "Ada" { Some("A-1") } else { None }})),
        )
        .await);
    }
    let get = |q: &str| {
        let (ctx, c, path) = (
            &ctx,
            c.clone(),
            format!("/api/cards?affiliation_body_id={body}&{q}"),
        );
        async move { call(ctx, &c, "GET", &path, None).await }
    };
    let all = ok(get("").await);
    assert_eq!(
        (names(&all), all["total"].as_i64()),
        (vec!["Ada", "Bruno", "Carla"], Some(3))
    );
    let second = ok(get("per_page=2&page=2").await);
    assert_eq!(
        (names(&second), second["total"].as_i64()),
        (vec!["Carla"], Some(3))
    );
    assert_eq!(names(&ok(get("validity=valid").await)), ["Bruno"]);
    assert_eq!(names(&ok(get("validity=expired").await)), ["Ada"]);
    assert_eq!(names(&ok(get("validity=future").await)), ["Carla"]);
    assert_eq!(
        names(&ok(get("card_type=musicante").await)),
        ["Ada", "Carla"]
    );
    assert_eq!(names(&ok(get("without_number=false").await)), ["Ada"]);
    assert_eq!(
        names(&ok(get("q=a-1").await)),
        ["Ada"],
        "il numero si cerca"
    );
    assert_eq!(
        names(&ok(get("valid_to_from=2099-01-01&sort=-name").await)),
        ["Carla", "Bruno"]
    );
    assert_eq!(
        names(&ok(get("sort=number").await))[0],
        "Ada",
        "i senza numero in fondo"
    );
    assert_eq!(
        ok(call(
            &ctx,
            &c,
            "GET",
            &format!("/api/cards/types?affiliation_body_id={body}"),
            None
        )
        .await),
        json!(["allievo", "musicante"])
    );
    assert!(names(&ok(get("empty=card_type").await)).is_empty());
    for bad in [
        "empty=number",
        "validity=oggi",
        "sort=eta",
        "without_number=forse",
    ] {
        assert_eq!(get(bad).await.status, 400, "{bad}");
    }
}

//! Pratiche e trasparenza: i contributi pubblici incassati nell'anno compaiono nella pagina
//! pubblica, senza accesso; quelli non incassati, di un altro anno o tolti dalla pubblicazione no.

use crate::common::{login, send, setup};
use crate::offerte::{call, ok, structure};
use serde_json::{Value, json};

#[laravel::test]
async fn contributi_pubblici_nella_pagina_trasparenza(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    structure(&ctx, &c).await;
    let entity = ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let types = ok(call(&ctx, &c, "GET", "/api/practice-types", None).await);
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
    let comune = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Comune di Sona", "kind": "comune"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let practice = |body: Value| {
        let (ctx, c) = (&ctx, &c);
        async move {
            ok(call(ctx, c, "POST", "/api/practices", Some(body)).await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let grant = |title: &str, received: Option<(&str, i64)>| {
        json!({"practice_type_id": kind("public_grant"), "legal_entity_id": entity, "party_id": comune,
               "title": title, "amount_cents": 1_200_000,
               "received_on": received.map(|r| r.0), "received_cents": received.map(|r| r.1)})
    };
    let corsi = practice(grant(
        "Contributo per i corsi di musica 2025",
        Some(("2025-06-10", 1_200_000)),
    ))
    .await;
    practice(grant(
        "Contributo per la sagra 2026",
        Some(("2026-03-01", 300_000)),
    ))
    .await;
    practice(grant("Domanda bando estate 2025", None)).await;
    let nascosto = practice(grant("Contributo riservato", Some(("2025-09-01", 50_000)))).await;
    // uno sponsor non è un contributo pubblico
    practice(json!({"practice_type_id": kind("sponsorship"), "legal_entity_id": entity, "title": "Sponsor maglie",
        "received_on": "2025-05-01", "received_cents": 80_000})).await;

    // uno stato fuori dal tipo e un incasso senza data non passano
    let mut wrong = grant("x", None);
    wrong["state"] = json!("signed");
    assert_eq!(
        call(&ctx, &c, "POST", "/api/practices", Some(wrong))
            .await
            .status,
        400
    );
    let mut half = grant("x", None);
    half["received_cents"] = json!(100);
    assert_eq!(
        call(&ctx, &c, "POST", "/api/practices", Some(half))
            .await
            .status,
        400
    );

    let mut hide = grant("Contributo riservato", Some(("2025-09-01", 50_000)));
    hide["published"] = json!(false);
    hide["state"] = json!("paid");
    assert_eq!(
        call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/practices/{nascosto}"),
            Some(hide)
        )
        .await
        .status,
        204
    );
    // la pagina di modifica legge la pratica per id
    let one = ok(call(&ctx, &c, "GET", &format!("/api/practices/{nascosto}"), None).await);
    assert_eq!(one["title"], "Contributo riservato");
    assert_eq!(one["published"], false);
    let missing = call(
        &ctx,
        &c,
        "GET",
        "/api/practices/00000000-0000-0000-0000-000000000000",
        None,
    )
    .await;
    assert_eq!(missing.status, 404);
    let list = ok(call(&ctx, &c, "GET", "/api/practices", None).await);
    assert_eq!(
        list["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == corsi.as_str())
            .unwrap()["state"],
        "applied"
    );

    // la pagina pubblica, senza accesso
    let page = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/public/transparency?year=2025",
        None,
        None,
    )
    .await;
    assert_eq!(page.status, 200, "{}", page.body);
    let grants = page.body["entities"][0]["grants"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(grants.len(), 1, "{grants:?}");
    assert_eq!(grants[0]["grantor"], "Comune di Sona");
    assert_eq!(grants[0]["received_cents"], 1_200_000);
    let y2026 = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/public/transparency?year=2026",
        None,
        None,
    )
    .await;
    assert_eq!(
        y2026.body["entities"][0]["grants"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

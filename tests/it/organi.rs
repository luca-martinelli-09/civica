//! Organi e cariche: chi le ha elette (le adunanze stanno su un libro a parte), lo storico, i
//! ruoli concessi fino a fine mandato, la trasparenza.

use crate::common::{login, setup};
use crate::offerte::{call, ok};
use serde_json::json;

#[laravel::test]
async fn cariche_con_chi_le_ha_elette_e_storico(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: serde_json::Value| v["id"].as_str().unwrap().to_owned();
    let entity = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(json!({"code": "pro-loco", "name": "Pro Loco APS",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await));
    let person = |first: &'static str| {
        let (ctx, c) = (&ctx, &c);
        async move {
            ok(call(
                ctx,
                c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first, "last_name": "Rossi"})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let (mario, lucia) = (person("Mario").await, person("Lucia").await);

    let catalog = ok(call(&ctx, &c, "GET", "/api/governance/catalog", None).await);
    assert!(
        catalog["body_types"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["code"] == "board")
    );
    let board = id(ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/bodies",
        Some(json!({"code": "cd", "name": "Consiglio direttivo",
        "body_type": "board", "legal_entity_id": entity})),
    )
    .await));
    // le adunanze stanno su un libro a parte: la carica ricorda chi l'ha eletta
    let elected = "Assemblea dei soci del 12/04/2025";
    let first = id(ok(call(&ctx, &c, "POST", "/api/offices", Some(json!({"body_id": board,
        "person_id": mario, "role": "president", "starts_on": "2025-04-12", "term_ends_on": "2028-04-11",
        "appointed_by": elected}))).await));
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offices",
        Some(json!({"body_id": board, "person_id": lucia, "role": "councillor"})),
    )
    .await);
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/offices",
        Some(json!({"body_id": board, "person_id": lucia, "role": "re"})),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "governance.invalid",
        "carica fuori dall'elenco"
    );
    let bodies = ok(call(&ctx, &c, "GET", "/api/bodies", None).await);
    let offices = bodies[0]["offices"].as_array().unwrap();
    assert_eq!(offices.len(), 2, "{bodies}");
    assert_eq!(offices[0]["appointed_by"], elected);
    assert_eq!(bodies[0]["past_offices"], json!([]));

    // Mario si dimette e Lucia diventa presidente: Mario resta nello storico
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offices/{first}/ending"),
        Some(json!({"ended_on": "2026-01-31", "end_reason": "Dimissioni"})),
    )
    .await);
    ok(call(&ctx, &c, "POST", "/api/offices", Some(json!({"body_id": board, "person_id": lucia,
        "role": "president", "starts_on": "2026-02-01", "appointed_by": "Consiglio direttivo del 01/02/2026"}))).await);
    let bodies = ok(call(&ctx, &c, "GET", "/api/bodies", None).await);
    let past = bodies[0]["past_offices"].as_array().unwrap();
    assert_eq!(past.len(), 1, "{bodies}");
    assert_eq!(
        (
            past[0]["person_name"].clone(),
            past[0]["appointed_by"].clone(),
            past[0]["end_reason"].clone()
        ),
        (json!("Mario Rossi"), json!(elected), json!("Dimissioni"))
    );
    assert_eq!(bodies[0]["offices"].as_array().unwrap().len(), 2);
}

#[laravel::test]
async fn avviso_invito_per_carica_che_concede_ruoli(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: serde_json::Value| v["id"].as_str().unwrap().to_owned();
    let entity = id(ok(call(&ctx, &c, "POST", "/api/legal-entities", Some(json!({"code": "asd",
        "name": "ASD Esempio", "legal_form": "asd", "tax_code": "01234567897", "fiscal_year_start_month": 1}))).await));
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/roles",
        Some(json!({"key": "segreteria", "name": "Segreteria",
        "permissions": ["person.read"]})),
    )
    .await);
    let r = call(
        &ctx,
        &c,
        "PUT",
        "/api/governance/office-roles/secretary/grants",
        Some(json!({"roles": ["segreteria"]})),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let board = id(ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/bodies",
        Some(json!({"code": "cd",
        "name": "Consiglio direttivo", "body_type": "board", "legal_entity_id": entity})),
    )
    .await));
    let sara = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Sara", "last_name": "Neri"})),
    )
    .await));
    let office = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offices",
        Some(json!({"body_id": board, "person_id": sara,
        "role": "secretary"})),
    )
    .await));
    let w = ok(call(&ctx, &c, "GET", "/api/governance/warnings", None).await);
    assert_eq!(w["people_to_invite"][0]["person_id"], sara.as_str(), "{w}");
    assert_eq!(
        w["people_to_invite"][0]["office_id"],
        office.as_str(),
        "{w}"
    );
    assert_eq!(w["people_to_invite"][0]["role_label"], "Segretario", "{w}");
    // la vecchia lista delle consegne non c'è più
    let r = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/offices/{office}/tasks"),
        None,
    )
    .await;
    assert_eq!(r.status, 404, "{}", r.body);
}

#[laravel::test]
async fn il_ruolo_del_presidente_scade_col_mandato(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: serde_json::Value| v["id"].as_str().unwrap().to_owned();
    let entity = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(json!({"code": "asd", "name": "ASD Esempio",
        "legal_form": "asd", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await));
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/roles",
        Some(json!({"key": "presidenza", "name": "Presidenza", "permissions": ["person.read"]})),
    )
    .await);
    let r = call(
        &ctx,
        &c,
        "PUT",
        "/api/governance/office-roles/president/grants",
        Some(json!({"roles": ["inesistente"]})),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "governance.invalid");
    let r = call(
        &ctx,
        &c,
        "PUT",
        "/api/governance/office-roles/president/grants",
        Some(json!({"roles": ["presidenza"]})),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let catalog = ok(call(&ctx, &c, "GET", "/api/governance/catalog", None).await);
    let president = catalog["roles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["code"] == "president")
        .unwrap()
        .clone();
    assert_eq!(president["grants_roles"], json!(["presidenza"]));

    let board = id(ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/bodies",
        Some(json!({"code": "cd", "name": "Consiglio direttivo",
        "body_type": "board", "legal_entity_id": entity})),
    )
    .await));
    let person = |first: &'static str, email: Option<&'static str>| {
        let (ctx, c) = (&ctx, &c);
        async move {
            ok(call(
                ctx,
                c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first, "last_name": "Verdi", "email": email})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let today = app::tenancy::today_offline();
    let appoint = |p: String, ends: chrono::NaiveDate| {
        let (ctx, c, board) = (&ctx, &c, board.clone());
        async move {
            ok(call(
                ctx,
                c,
                "POST",
                "/api/offices",
                Some(
                    json!({"body_id": board, "person_id": p, "role": "president",
                "starts_on": "2024-01-01", "term_ends_on": ends}),
                ),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    // Lucia è presidente in carica: il ruolo le dà accesso
    let lucia = person("Lucia", Some("lucia.presidente@example.org")).await;
    let l = crate::portale::account_for(&ctx, &c, &lucia, "lucia.presidente@example.org").await;
    assert_eq!(
        call(&ctx, &l, "GET", "/api/bodies", None).await.status,
        403,
        "prima della nomina"
    );
    let office = appoint(lucia.clone(), today + chrono::Duration::days(30)).await;
    assert_eq!(
        call(&ctx, &l, "GET", "/api/bodies", None).await.status,
        200,
        "presidente in carica"
    );
    // Ugo aveva il mandato fino a ieri: il ruolo è scaduto da solo
    let ugo = person("Ugo", Some("ugo.uscente@example.org")).await;
    let u = crate::portale::account_for(&ctx, &c, &ugo, "ugo.uscente@example.org").await;
    appoint(ugo, today - chrono::Duration::days(1)).await;
    assert_eq!(
        call(&ctx, &u, "GET", "/api/bodies", None).await.status,
        403,
        "mandato scaduto"
    );
    // Marco senza account: compare fra le persone da invitare, e la vecchia lista delle consegne non c'è più
    let marco_person = person("Marco", None).await;
    let marco = appoint(marco_person.clone(), today + chrono::Duration::days(30)).await;
    assert_eq!(
        call(
            &ctx,
            &c,
            "GET",
            &format!("/api/offices/{marco}/tasks"),
            None
        )
        .await
        .status,
        404,
        "rotta tolta"
    );
    let w = ok(call(&ctx, &c, "GET", "/api/governance/warnings", None).await);
    assert_eq!(
        w["people_to_invite"][0]["person_id"],
        marco_person.as_str(),
        "{w}"
    );
    assert_eq!(w["people_to_invite"].as_array().unwrap().len(), 1, "{w}");

    // Lucia lascia: il ruolo finisce con la carica
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offices/{office}/ending"),
        Some(json!({"ended_on": today - chrono::Duration::days(1), "end_reason": "Dimissioni"})),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    assert_eq!(
        call(&ctx, &l, "GET", "/api/bodies", None).await.status,
        403,
        "dimessa"
    );
    let w = ok(call(&ctx, &c, "GET", "/api/governance/warnings", None).await);
    assert_eq!(w["single_admin"], w["admins"] == 1, "{w}");
    assert!(
        w["terms_ending"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["id"] == marco.as_str())
    );
}

#[laravel::test]
async fn consiglio_e_compensi_nella_trasparenza(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: serde_json::Value| v["id"].as_str().unwrap().to_owned();
    let entity = id(ok(call(&ctx, &c, "POST", "/api/legal-entities", Some(json!({"code": "pro-loco",
        "name": "Pro Loco APS", "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1}))).await));
    let board = id(ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/bodies",
        Some(json!({"code": "cd", "name": "Consiglio direttivo",
        "body_type": "board", "legal_entity_id": entity})),
    )
    .await));
    let person = |first: &str| {
        let (ctx, c, body) = (
            &ctx,
            c.clone(),
            json!({"first_name": first, "last_name": "Verdi"}),
        );
        async move { id(ok(call(ctx, &c, "POST", "/api/persons", Some(body)).await)) }
    };
    let (mario, lucia) = (person("Mario").await, person("Lucia").await);
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/offices",
        Some(json!({"body_id": board, "person_id": mario,
        "role": "president", "compensation_cents": -1})),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "governance.invalid");
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offices",
        Some(json!({"body_id": board, "person_id": mario,
        "role": "president", "compensation_cents": 120000})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offices",
        Some(json!({"body_id": board, "person_id": lucia,
        "role": "councillor", "compensation_cents": 0})),
    )
    .await);
    let bodies = ok(call(&ctx, &c, "GET", "/api/bodies", None).await);
    assert_eq!(bodies[0]["offices"][0]["compensation_cents"], 120000);

    let year = chrono::Utc::now().format("%Y").to_string();
    let public = || {
        let path = format!("/api/public/transparency?year={year}");
        let ctx = &ctx;
        async move {
            crate::common::send(&ctx.app, "GET", &ctx.a, &path, None, None)
                .await
                .body
        }
    };
    let entity_of = |t: &serde_json::Value| {
        t["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == "Pro Loco APS")
            .unwrap()
            .clone()
    };
    assert_eq!(
        entity_of(&public().await)["bodies"],
        json!([]),
        "non pubblicato"
    );
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/bodies/{board}/publication"),
        Some(json!({"published": true})),
    )
    .await;
    assert_eq!(r.status, axum::http::StatusCode::NO_CONTENT);
    let shown = entity_of(&public().await);
    let offices = &shown["bodies"][0]["offices"];
    assert_eq!(shown["bodies"][0]["name"], "Consiglio direttivo");
    assert_eq!(
        (
            offices[0]["name"].as_str(),
            offices[0]["compensation_cents"].as_i64()
        ),
        (Some("Mario Verdi"), Some(120000))
    );
    assert_eq!(offices[1]["compensation_cents"], 0);
}

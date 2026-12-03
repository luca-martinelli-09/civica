//! API pubblica: un'integrazione esterna legge le iscrizioni con una chiave dell'ente, a pagine;
//! senza chiave, con la chiave di un altro ente, senza il permesso o revocata non legge nulla.

use crate::common::{login, setup};
use crate::offerte::{call, ok, person, structure};
use serde_json::{Value, json};

async fn get(
    ctx: &crate::common::Ctx,
    slug: &str,
    path: &str,
    key: Option<&str>,
) -> crate::common::Resp {
    use axum::body::Body;
    use axum::http::{Request, header};
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let mut req = Request::builder()
        .uri(path)
        .header(header::HOST, format!("{slug}.localhost:5173"));
    if let Some(key) = key {
        req = req.header(header::AUTHORIZATION, format!("Bearer {key}"));
    }
    let res = ctx
        .app
        .clone()
        .oneshot(req.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    crate::common::Resp {
        status,
        session_cookie: None,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        raw: bytes.to_vec(),
    }
}

#[laravel::test]
async fn integrazione_legge_le_iscrizioni_con_la_chiave(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "judo", "name": "Judo",
        "offer_type_id": kind, "section_id": unit, "status": "published",
        "starts_on": "2026-01-01", "ends_on": "2026-12-31"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for name in ["Ada", "Bea", "Cleo"] {
        let p = person(&ctx, &c, name, "2014-02-02").await;
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": p})),
        )
        .await);
    }
    let bad = call(
        &ctx,
        &c,
        "POST",
        "/api/api-keys",
        Some(json!({"name": "x", "scopes": ["persons.write"]})),
    )
    .await;
    assert_eq!(bad.status, 400);
    let key = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/api-keys",
        Some(json!({"name": "Gestionale della palestra", "scopes": ["enrollments.read"]})),
    )
    .await);
    let token = key["token"].as_str().unwrap().to_owned();
    let offers_only = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/api-keys",
        Some(json!({"name": "Sito", "scopes": ["offers.read"]})),
    )
    .await)["token"]
        .as_str()
        .unwrap()
        .to_owned();

    assert_eq!(
        get(&ctx, &ctx.a, "/api/v1/enrollments", None).await.status,
        401
    );
    assert_eq!(
        get(&ctx, &ctx.a, "/api/v1/enrollments", Some("gak_sbagliata"))
            .await
            .status,
        401
    );
    assert_eq!(
        get(&ctx, &ctx.a, "/api/v1/enrollments", Some(&offers_only))
            .await
            .status,
        403
    );
    assert_eq!(
        get(&ctx, &ctx.a, "/api/v1/offers", Some(&offers_only))
            .await
            .status,
        200
    );
    // la chiave di un ente non apre un altro ente
    assert_eq!(
        get(&ctx, &ctx.b, "/api/v1/enrollments", Some(&token))
            .await
            .status,
        401
    );

    let first = get(
        &ctx,
        &ctx.a,
        &format!("/api/v1/enrollments?offer_id={offer}&limit=2"),
        Some(&token),
    )
    .await;
    assert_eq!(first.status, 200, "{}", first.body);
    assert_eq!(first.body["data"].as_array().unwrap().len(), 2);
    assert_eq!(first.body["data"][0]["offer_code"], "judo");
    let cursor = first.body["next_cursor"].as_str().unwrap().to_owned();
    let second = get(
        &ctx,
        &ctx.a,
        &format!("/api/v1/enrollments?offer_id={offer}&limit=2&cursor={cursor}"),
        Some(&token),
    )
    .await;
    assert_eq!(second.body["data"].as_array().unwrap().len(), 1);
    assert!(second.body["next_cursor"].is_null());
    // un filtro non valido è un errore, non un filtro ignorato
    let bad = get(&ctx, &ctx.a, "/api/v1/enrollments?cursor=x", Some(&token)).await;
    assert_eq!(bad.status, 400);
    assert_eq!(bad.body["error"]["code"], "request.invalid");
    let names: Vec<String> = first.body["data"]
        .as_array()
        .unwrap()
        .iter()
        .chain(second.body["data"].as_array().unwrap())
        .map(|e| e["first_name"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(names.len(), 3);

    let keys = ok(call(&ctx, &c, "GET", "/api/api-keys", None).await);
    let mine = keys
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == key["id"])
        .unwrap();
    assert!(!mine["last_used_at"].is_null());
    assert!(token.starts_with(mine["prefix"].as_str().unwrap()));
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/api-keys/{}/revoke", key["id"].as_str().unwrap()),
        None,
    )
    .await);
    assert_eq!(
        get(&ctx, &ctx.a, "/api/v1/enrollments", Some(&token))
            .await
            .status,
        401
    );
}

#[laravel::test]
async fn oltre_il_limite_al_minuto_la_chiave_aspetta(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let key = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/api-keys",
        Some(json!({"name": "Integrazione impaziente", "scopes": ["offers.read"]})),
    )
    .await);
    let token = key["token"].as_str().unwrap().to_owned();
    for _ in 0..app::actions::api_keys::RATE_PER_MINUTE {
        assert_eq!(
            get(&ctx, &ctx.a, "/api/v1/offers", Some(&token))
                .await
                .status,
            200
        );
    }
    let over = get(&ctx, &ctx.a, "/api/v1/offers", Some(&token)).await;
    assert_eq!(
        (over.status.as_u16(), over.body["error"]["code"].as_str()),
        (429, Some("api_key.rate_limited"))
    );
    // un'altra chiave dello stesso ente non ne risente
    let other = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/api-keys",
        Some(json!({"name": "Sito", "scopes": ["offers.read"]})),
    )
    .await);
    assert_eq!(
        get(&ctx, &ctx.a, "/api/v1/offers", other["token"].as_str())
            .await
            .status,
        200
    );
    // passato il minuto si riparte
    let tenant: uuid::Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    sqlx::query("update api_key set window_started_at = now() - interval '2 minutes'")
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(
        get(&ctx, &ctx.a, "/api/v1/offers", Some(&token))
            .await
            .status,
        200
    );
}

//! API pubblica: un'integrazione esterna legge le iscrizioni con una chiave dell'ente, a pagine;
//! senza chiave, con la chiave di un altro ente, senza il permesso o revocata non legge nulla.

use crate::common::{login, setup};
use crate::offerte::{call, ok, person, structure};
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};

async fn get(
    ctx: &crate::common::Ctx,
    slug: &str,
    path: &str,
    key: Option<&str>,
) -> crate::common::Resp {
    get_from(ctx, slug, path, key, None).await
}

/// Come `get`, dall'indirizzo `ip` (dietro il proxy fidato dei test).
async fn get_from(
    ctx: &crate::common::Ctx,
    slug: &str,
    path: &str,
    key: Option<&str>,
    ip: Option<&str>,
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
    if let Some(ip) = ip {
        req = req.header("x-forwarded-for", ip);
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
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        sql::query("update api_key set window_started_at = now() - interval '2 minutes'")
            .exec()
            .await
    })
    .await
    .unwrap();
    assert_eq!(
        get(&ctx, &ctx.a, "/api/v1/offers", Some(&token))
            .await
            .status,
        200
    );
}

#[laravel::test]
async fn scadenza_indirizzi_e_segreto_della_chiave(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let create = |body: Value| {
        let c = c.clone();
        let ctx = &ctx;
        async move { call(ctx, &c, "POST", "/api/api-keys", Some(body)).await }
    };
    // scadenza passata e indirizzi non validi: rifiutati
    let past = create(
        json!({"name": "x", "scopes": ["offers.read"], "expires_at": "2020-01-01T00:00:00Z"}),
    )
    .await;
    assert_eq!(past.status, 400, "{}", past.body);
    let bad_ip =
        create(json!({"name": "x", "scopes": ["offers.read"], "allowed_ips": ["10.0.0.0/40"]}))
            .await;
    assert_eq!(bad_ip.status, 400, "{}", bad_ip.body);

    let key = ok(create(json!({
        "name": "Sito", "description": "Il calendario del sito", "scopes": ["offers.read"],
        "expires_at": "2099-01-01T00:00:00Z", "allowed_ips": ["203.0.113.0/24", " 198.51.100.7 "],
    }))
    .await);
    let token = key["token"].as_str().unwrap().to_owned();
    let from = |ip: Option<&'static str>| {
        let token = token.clone();
        let ctx = &ctx;
        async move {
            get_from(ctx, &ctx.a, "/api/v1/offers", Some(&token), ip)
                .await
                .status
        }
    };
    assert_eq!(from(Some("203.0.113.9")).await, 200);
    assert_eq!(from(Some("198.51.100.7")).await, 200);
    assert_eq!(from(Some("198.51.100.8")).await, 403);
    assert_eq!(from(None).await, 403, "senza indirizzo non passa");

    // l'elenco mostra i dati della chiave e l'ultimo uso, mai la chiave intera
    let keys = ok(call(&ctx, &c, "GET", "/api/api-keys", None).await);
    let mine = keys
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == key["id"])
        .unwrap();
    assert_eq!(mine["description"], "Il calendario del sito");
    assert_eq!(
        mine["allowed_ips"],
        json!(["203.0.113.0/24", "198.51.100.7"])
    );
    assert!(
        mine["expires_at"]
            .as_str()
            .unwrap()
            .starts_with("2099-01-01")
    );
    assert!(!mine["last_used_at"].is_null());
    assert!(mine.get("token").is_none() && mine.get("token_hash").is_none());
    assert!(!keys.to_string().contains(&token));

    // l'ultimo uso si aggiorna al più una volta al minuto
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let last_used = async || {
        tenancy::run(tenant, async || {
            sql::query("select last_used_at::text from api_key where name = 'Sito'")
                .scalar_one::<String>()
                .await
        })
        .await
        .unwrap()
    };
    tenancy::run(tenant, async || {
        sql::query("update api_key set last_used_at = '2026-01-01 10:00:00' where name = 'Sito'")
            .exec()
            .await
    })
    .await
    .unwrap();
    assert_eq!(from(Some("203.0.113.9")).await, 200);
    let renewed = last_used().await;
    assert!(!renewed.starts_with("2026-01-01"), "{renewed}");
    assert_eq!(from(Some("203.0.113.9")).await, 200);
    assert_eq!(last_used().await, renewed, "entro il minuto resta uguale");

    // scaduta: non apre più nulla
    tenancy::run(tenant, async || {
        sql::query(
            "update api_key set expires_at = now() - interval '1 second' where name = 'Sito'",
        )
        .exec()
        .await
    })
    .await
    .unwrap();
    assert_eq!(from(Some("203.0.113.9")).await, 401);
}

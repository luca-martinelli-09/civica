//! API pubblica: un'integrazione esterna legge le iscrizioni con una chiave dell'ente, a pagine;
//! senza chiave, con la chiave di un altro ente, senza il permesso o revocata non legge nulla.

use crate::common::{login, send, setup};
use crate::offers::{call, ok, person, structure};
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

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
        Some(json!({"name": "x", "levels": {"altro": "read"}})),
    )
    .await;
    assert_eq!(bad.status, 400);
    let key = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/api-keys",
        Some(json!({"name": "Gestionale della palestra", "levels": {"activities": "read"}})),
    )
    .await);
    let token = key["token"].as_str().unwrap().to_owned();
    // una chiave di prima dei livelli per area: vale coi suoi `scopes`, come sempre
    let offers_only = &format!("gak_prima-{}", uuid::Uuid::new_v4());
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        sql::query(
            "insert into api_key (name, prefix, token_hash, scopes) values ('Sito', 'gak_chiave-d', $1, '[\"offers.read\"]')",
        )
        .bind(Sha256::digest(offers_only.as_bytes()).to_vec())
        .exec()
        .await
    })
    .await
    .unwrap();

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
        get(&ctx, &ctx.a, "/api/v1/enrollments", Some(offers_only))
            .await
            .status,
        403
    );
    assert_eq!(
        get(&ctx, &ctx.a, "/api/v1/offers", Some(offers_only))
            .await
            .status,
        200
    );
    // senza un account che l'ha creata, l'API interna non si apre
    assert_eq!(
        with_key(&ctx, "GET", "/api/offers", offers_only, None)
            .await
            .status,
        401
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

    let keys = ok(call(&ctx, &c, "GET", "/api/api-keys", None).await)["keys"].clone();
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
        &format!("/api/api-keys/{}/revocation", key["id"].as_str().unwrap()),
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
        Some(json!({"name": "Integrazione impaziente", "levels": {"activities": "read"}})),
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
        Some(json!({"name": "Sito", "levels": {"activities": "read"}})),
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
        json!({"name": "x", "levels": {"activities": "read"}, "expires_at": "2020-01-01T00:00:00Z"}),
    )
    .await;
    assert_eq!(past.status, 400, "{}", past.body);
    let bad_ip = create(
        json!({"name": "x", "levels": {"activities": "read"}, "allowed_ips": ["10.0.0.0/40"]}),
    )
    .await;
    assert_eq!(bad_ip.status, 400, "{}", bad_ip.body);

    let key = ok(create(json!({
        "name": "Sito", "description": "Il calendario del sito", "levels": {"activities": "read"},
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
    let keys = ok(call(&ctx, &c, "GET", "/api/api-keys", None).await)["keys"].clone();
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

/// Una richiesta all'API con la chiave `key` (e niente cookie).
async fn with_key(
    ctx: &crate::common::Ctx,
    method: &str,
    path: &str,
    key: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    with_headers(
        ctx,
        method,
        path,
        &[("authorization", &format!("Bearer {key}"))],
        body,
    )
    .await
}

async fn with_headers(
    ctx: &crate::common::Ctx,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<Value>,
) -> crate::common::Resp {
    use axum::body::Body;
    use axum::http::{Method, Request, header};
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let mut req = Request::builder()
        .method(Method::from_bytes(method.as_bytes()).unwrap())
        .uri(path)
        .header(header::HOST, format!("{}.localhost:5173", ctx.a));
    for (name, value) in headers {
        req = req.header(*name, *value);
    }
    let req = match body {
        Some(b) => req
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b.to_string())),
        None => req.body(Body::empty()),
    }
    .unwrap();
    let res = ctx.app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    crate::common::Resp {
        status,
        session_cookie: None,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        raw: bytes.to_vec(),
    }
}

/// Fra sei mesi, come la manda la pagina.
fn in_six_months() -> String {
    (chrono::Utc::now() + chrono::Duration::days(180)).to_rfc3339()
}

/// Una chiave nuova di chi ha il cookie `c`, coi livelli `levels`.
async fn new_key(ctx: &crate::common::Ctx, c: &str, levels: Value) -> String {
    let writes = levels.to_string().contains("write");
    let mut body = json!({ "name": "Integrazione", "levels": levels });
    if writes {
        body["expires_at"] = json!(in_six_months());
    }
    ok(call(ctx, c, "POST", "/api/api-keys", Some(body)).await)["token"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[laravel::test]
async fn la_chiave_apre_l_api_interna_area_per_area(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    // per ogni area: in lettura la GET passa e la scrittura no, le altre aree (nessuno) nemmeno in GET
    let paths = [
        ("registry", "/api/persons"),
        ("membership", "/api/memberships"),
        ("activities", "/api/offers"),
        ("bookings", "/api/spaces"),
        ("accounting", "/api/cost-centers"),
        ("documents", "/api/document-types"),
        ("exports", "/api/imports"),
        ("settings", "/api/roles"),
    ];
    for (area, path) in paths {
        let key = new_key(&ctx, &c, json!({ area: "read" })).await;
        let read = with_key(&ctx, "GET", path, &key, None).await;
        assert_eq!(read.status, 200, "{area}: {}", read.body);
        assert_eq!(
            with_key(&ctx, "POST", path, &key, Some(json!({})))
                .await
                .status,
            403,
            "{area}"
        );
        for (other, other_path) in paths.iter().filter(|(a, _)| *a != area) {
            assert_eq!(
                with_key(&ctx, "GET", other_path, &key, None).await.status,
                403,
                "{area} non apre {other}"
            );
        }
    }

    // in scrittura: crea, e il registro tiene la chiave
    let key = new_key(&ctx, &c, json!({ "registry": "write" })).await;
    let created = with_key(
        &ctx,
        "POST",
        "/api/persons",
        &key,
        Some(json!({ "first_name": "Mario", "last_name": "Rossi" })),
    )
    .await;
    assert_eq!(created.status, 201, "{}", created.body);
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let (method, status, name): (String, i32, String) = tenancy::run(tenant, async || {
        sql::query(
            "select l.after->>'method', (l.after->>'status')::int, l.after->>'name'
             from audit_log l join api_key k on k.id = l.entity_id
             where l.action = 'api_key' and l.entity = 'api_key' and k.prefix = $1
               and l.account_id = k.created_by_account_id
             order by l.id desc limit 1",
        )
        .bind(&key[..12])
        .one()
        .await
    })
    .await
    .unwrap();
    assert_eq!(
        (method.as_str(), status, name.as_str()),
        ("POST", 201, "Integrazione")
    );

    // percorsi chiusi, tutela e dati sanitari esclusi anche con tutto in scrittura
    let all = new_key(
        &ctx,
        &c,
        json!({ "registry": "write", "membership": "write", "activities": "write", "bookings": "write",
                "accounting": "write", "documents": "write", "exports": "write", "settings": "write" }),
    )
    .await;
    for (method, path) in [
        ("GET", "/api/safeguarding-reports"),
        ("GET", "/api/safeguarding"),
        ("POST", "/api/auth/logout"),
        ("PUT", "/api/me/locale"),
        ("GET", "/api/api-keys"),
        ("POST", "/api/api-keys"),
    ] {
        assert_eq!(
            with_key(&ctx, method, path, &all, Some(json!({})))
                .await
                .status,
            403,
            "{method} {path}"
        );
    }
    structure(&ctx, &c).await;
    let structure = ok(call(&ctx, &c, "GET", "/api/structure", None).await);
    let entity = structure["legal_entities"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let person = created.body["id"].as_str().unwrap().to_owned();
    let officer = with_key(
        &ctx,
        "PUT",
        &format!("/api/legal-entities/{entity}/safeguarding-officer"),
        &all,
        Some(json!({ "person_id": person, "contact_email": null, "public": true })),
    )
    .await;
    assert_eq!(officer.status, 403, "{}", officer.body);
    // con la sessione lo stesso account può
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/legal-entities/{entity}/safeguarding-officer"),
        Some(json!({ "person_id": person, "contact_email": null, "public": true })),
    )
    .await);

    // chiave e cookie della sessione insieme: rifiutata, non si mescolano
    let mixed = with_headers(
        &ctx,
        "GET",
        "/api/persons",
        &[("authorization", &format!("Bearer {all}")), ("cookie", &c)],
        None,
    )
    .await;
    assert_eq!(mixed.status, 400, "{}", mixed.body);
    // una chiave sbagliata non ripiega sulla sessione
    assert_eq!(
        with_key(&ctx, "GET", "/api/persons", "gak_sbagliata", None)
            .await
            .status,
        401
    );
}

#[laravel::test]
async fn chiavi_in_scrittura_solo_agli_amministratori_e_con_scadenza(app: laravel::Application) {
    let ctx = setup(&app).await;
    let anna = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let create = |c: String, body: Value| {
        let ctx = &ctx;
        async move { call(ctx, &c, "POST", "/api/api-keys", Some(body)).await }
    };
    let write = json!({ "registry": "write" });
    // in scrittura senza scadenza o oltre un anno: 400
    let none = create(anna.clone(), json!({ "name": "x", "levels": write })).await;
    assert_eq!(none.status, 400, "{}", none.body);
    let far = (chrono::Utc::now() + chrono::Duration::days(400)).to_rfc3339();
    let late = create(
        anna.clone(),
        json!({ "name": "x", "levels": write, "expires_at": far }),
    )
    .await;
    assert_eq!(late.status, 400, "{}", late.body);
    // tutto a nessuno: 400
    let empty = create(
        anna.clone(),
        json!({ "name": "x", "levels": { "registry": "none" } }),
    )
    .await;
    assert_eq!(empty.status, 400, "{}", empty.body);
    assert_eq!(
        ok(call(&ctx, &anna, "GET", "/api/api-keys", None).await)["can_write"],
        true
    );

    // Carla gestisce le chiavi e legge le persone, ma non è amministratrice
    let post = |path: &'static str, body: Value| {
        let ctx = &ctx;
        let anna = anna.clone();
        async move { ok(send(&ctx.app, "POST", &ctx.a, path, Some(&anna), Some(body)).await) }
    };
    let role = post(
        "/api/roles",
        json!({ "key": "chiavi", "name": "Chiavi", "permissions": ["person.read", "api_key.manage"] }),
    )
    .await;
    let person = post(
        "/api/persons",
        json!({ "first_name": "Carla", "last_name": "Neri", "email": "carla@example.org" }),
    )
    .await;
    let account = post(
        "/api/accounts/invitations",
        json!({ "person_id": person["id"] }),
    )
    .await;
    let account = uuid::Uuid::parse_str(account["account_id"].as_str().unwrap()).unwrap();
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    crate::common::activate(tenant, account, "password-di-carla").await;
    post(
        "/api/role-assignments",
        json!({ "account_id": account, "role_id": role["id"] }),
    )
    .await;
    let carla = login(&ctx.app, &ctx.a, "carla@example.org", "password-di-carla")
        .await
        .session_cookie
        .unwrap();
    assert_eq!(
        ok(call(&ctx, &carla, "GET", "/api/api-keys", None).await)["can_write"],
        false
    );
    let denied = create(
        carla.clone(),
        json!({ "name": "x", "levels": write, "expires_at": in_six_months() }),
    )
    .await;
    assert_eq!(denied.status, 403, "{}", denied.body);
    // in lettura sì, ma mai oltre i suoi permessi: le persone sì, i ruoli no
    let key = new_key(
        &ctx,
        &carla,
        json!({ "registry": "read", "settings": "read" }),
    )
    .await;
    assert_eq!(
        with_key(&ctx, "GET", "/api/persons", &key, None)
            .await
            .status,
        200
    );
    assert_eq!(
        with_key(&ctx, "GET", "/api/roles", &key, None).await.status,
        403
    );
    let keys = ok(call(&ctx, &anna, "GET", "/api/api-keys", None).await);
    let mine = keys["keys"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| token_starts(&key, k))
        .unwrap()
        .clone();
    assert_eq!(mine["created_by"], "Carla Neri");
    assert_eq!(mine["levels"]["registry"], "read");
    assert_eq!(mine["levels"]["accounting"], "none");

    let activities = new_key(&ctx, &carla, json!({"activities":"read"})).await;
    assert_eq!(
        get(&ctx, &ctx.a, "/api/v1/enrollments", Some(&activities))
            .await
            .status,
        200
    );
    // La chiave da sola non sostituisce il permesso di leggere le persone.
    let role_id: uuid::Uuid = role["id"].as_str().unwrap().parse().unwrap();
    tenancy::run(tenant, async || {
        sql::query("delete from role_permission where role_id=$1 and permission='person.read'")
            .bind(role_id)
            .exec()
            .await
    })
    .await
    .unwrap();
    assert_eq!(
        get(&ctx, &ctx.a, "/api/v1/enrollments", Some(&activities))
            .await
            .status,
        403
    );
    tenancy::run(tenant, async || {
        sql::query("delete from role_permission where role_id=$1 and permission='api_key.manage'")
            .bind(role_id)
            .exec()
            .await
    })
    .await
    .unwrap();
    assert_eq!(
        get(&ctx, &ctx.a, "/api/v1/offers", Some(&activities))
            .await
            .status,
        401
    );
    tenancy::run(tenant,async || {
        sql::query("insert into role_permission(role_id,permission) values ($1,'person.read'),($1,'api_key.manage')").bind(role_id).exec().await
    }).await.unwrap();
    // Carla disattivata: la chiave non vale più
    tenancy::run(tenant, async || {
        sql::query("update account set status = 'disabled' where id = $1")
            .bind(account)
            .exec()
            .await
    })
    .await
    .unwrap();
    assert_eq!(
        with_key(&ctx, "GET", "/api/persons", &key, None)
            .await
            .status,
        401
    );
    for path in ["/api/v1/enrollments", "/api/v1/offers"] {
        assert_eq!(get(&ctx, &ctx.a, path, Some(&activities)).await.status, 401);
    }
}

fn token_starts(token: &str, key: &Value) -> bool {
    token.starts_with(key["prefix"].as_str().unwrap())
}

#[laravel::test]
async fn la_chiave_sull_api_interna_ha_il_suo_limite(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let key = new_key(&ctx, &c, json!({ "registry": "read" })).await;
    for _ in 0..app::actions::api_keys::RATE_PER_MINUTE {
        assert_eq!(
            with_key(&ctx, "GET", "/api/tags", &key, None).await.status,
            200
        );
    }
    let over = with_key(&ctx, "GET", "/api/tags", &key, None).await;
    assert_eq!(
        (over.status.as_u16(), over.body["error"]["code"].as_str()),
        (429, Some("api_key.rate_limited"))
    );
}

#[laravel::test]
async fn la_chiave_non_apre_sessioni(app: laravel::Application) {
    use axum::body::Body;
    use axum::http::{Request, header};
    use tower::ServiceExt;
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let key = new_key(&ctx, &c, json!({ "registry": "read" })).await;
    // un client che tiene i cookie: senza `sid` nella risposta, la seconda chiamata passa ancora
    for _ in 0..2 {
        let req = Request::builder()
            .uri("/api/persons")
            .header(header::HOST, format!("{}.localhost:5173", ctx.a))
            .header(header::AUTHORIZATION, format!("Bearer {key}"))
            .body(Body::empty())
            .unwrap();
        let res = ctx.app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), 200);
        // né cookie né riga in `sessions`: per la chiave `StartSession` non gira
        assert!(res.headers().get(header::SET_COOKIE).is_none());
    }
}

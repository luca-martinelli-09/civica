//! Console della piattaforma: l'operatore entra in un ente per assistenza solo con un motivo, il
//! link vale una volta, le scritture portano l'operatore nell'audit e l'ente vede ogni accesso.

use crate::common::{login, send, setup};
use crate::offerte::{call, ok};
use serde_json::json;

#[laravel::test]
async fn accesso_di_supporto_registrato_e_visibile_all_ente(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let email = format!("op-{}@piattaforma.example", uuid::Uuid::new_v4().simple());
    sqlx::query("insert into platform.operator (email, name, password_hash) values ($1, 'Olga Supporto', $2)")
        .bind(&email)
        .bind(app::auth::hash_password("password-dell-operatore").await.unwrap())
        .execute(&ctx.owner)
        .await
        .unwrap();
    let wrong = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/platform/login",
        None,
        Some(json!({"email": email, "password": "sbagliata"})),
    )
    .await;
    assert_eq!(wrong.status, 401);
    let jar = operator_cookie(&ctx, &email, "password-dell-operatore").await;
    let console = |method: &'static str, path: String, body: Option<serde_json::Value>| {
        let (ctx, jar) = (&ctx, jar.clone());
        async move { send(&ctx.app, method, &ctx.a, &path, Some(&jar), body).await }
    };
    // senza cookie la console non risponde
    assert_eq!(
        send(&ctx.app, "GET", &ctx.a, "/api/platform/tenants", None, None)
            .await
            .status,
        401
    );
    let list = console("GET", format!("/api/platform/tenants?q={}", ctx.a), None).await;
    let tenant = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["slug"] == ctx.a.as_str())
        .unwrap()
        .clone();
    let id = tenant["id"].as_str().unwrap();
    let accounts = console("GET", format!("/api/platform/tenants/{id}/accounts"), None).await;
    let anna = accounts
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["email"] == "anna@example.org")
        .unwrap()["id"]
        .clone();

    let short = console(
        "POST",
        format!("/api/platform/tenants/{id}/support"),
        Some(json!({"account_id": anna, "reason": "aiuto", "minutes": 15})),
    )
    .await;
    assert_eq!(short.status, 400, "il motivo vuole almeno 10 caratteri");
    let link = console("POST", format!("/api/platform/tenants/{id}/support"),
        Some(json!({"account_id": anna, "reason": "Ticket 42: ricevuta con il codice fiscale sbagliato", "minutes": 15}))).await;
    assert_eq!(link.status, 201, "{}", link.body);
    let url = link.body["url"].as_str().unwrap();
    let path = &url[url.find("/api/").unwrap()..];

    let entered = send(&ctx.app, "GET", &ctx.a, path, None, None).await;
    assert_eq!(entered.status, 303);
    let session = entered.session_cookie.expect("sessione di supporto");
    // il link vale una volta
    assert_eq!(
        send(&ctx.app, "GET", &ctx.a, path, None, None).await.status,
        400
    );
    let me = ok(call(&ctx, &session, "GET", "/api/me", None).await);
    assert_eq!(me["support_operator"], "Olga Supporto");
    assert_eq!(me["email"], "anna@example.org");
    // una scrittura in assistenza porta l'operatore nell'audit
    ok(call(
        &ctx,
        &session,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Creata", "last_name": "Dal Supporto"})),
    )
    .await);

    let seen = ok(call(&ctx, &c, "GET", "/api/support-accesses", None).await);
    assert_eq!(seen[0]["operator_name"], "Olga Supporto");
    assert_eq!(
        seen[0]["reason"],
        "Ticket 42: ricevuta con il codice fiscale sbagliato"
    );
    assert!(!seen[0]["claimed_at"].is_null());
    assert!(seen[0]["changes"].as_i64().unwrap() >= 1, "{seen}");
    // la sessione normale non ha un operatore
    assert!(ok(call(&ctx, &c, "GET", "/api/me", None).await)["support_operator"].is_null());
}

#[laravel::test]
async fn ente_disattivato_in_sola_lettura_e_riattivato(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let email = format!("op-{}@piattaforma.example", uuid::Uuid::new_v4().simple());
    sqlx::query("insert into platform.operator (email, name, password_hash) values ($1, 'Olga Supporto', $2)")
        .bind(&email)
        .bind(app::auth::hash_password("password-dell-operatore").await.unwrap())
        .execute(&ctx.owner)
        .await
        .unwrap();
    let jar = operator_cookie(&ctx, &email, "password-dell-operatore").await;
    let id: uuid::Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let set = |status: &'static str| {
        let (ctx, jar) = (&ctx, jar.clone());
        async move {
            send(
                &ctx.app,
                "POST",
                &ctx.a,
                &format!("/api/platform/tenants/{id}/status"),
                Some(&jar),
                Some(json!({"status": status})),
            )
            .await
            .status
        }
    };
    let person = || json!({"first_name": "Nuova", "last_name": "Persona"});
    assert_eq!(
        ok(call(&ctx, &c, "GET", "/api/me", None).await)["read_only"],
        false
    );
    assert_eq!(set("suspended").await, 400, "solo attivo o disattivo");

    // disattivo: si entra, si legge e si esporta, non si modifica
    assert_eq!(set("inactive").await, 204);
    assert_eq!(
        ok(call(&ctx, &c, "GET", "/api/me", None).await)["read_only"],
        true
    );
    let write = call(&ctx, &c, "POST", "/api/persons", Some(person())).await;
    assert_eq!(write.status, 403);
    assert_eq!(write.body["error"]["code"], "tenant.read_only");
    ok(call(&ctx, &c, "GET", "/api/persons", None).await);
    ok(call(&ctx, &c, "GET", "/api/config/export", None).await);
    assert!(
        login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
            .await
            .session_cookie
            .is_some()
    );

    // riattivato: di nuovo tutto
    assert_eq!(set("active").await, 204);
    assert_eq!(
        ok(call(&ctx, &c, "GET", "/api/me", None).await)["read_only"],
        false
    );
    ok(call(&ctx, &c, "POST", "/api/persons", Some(person())).await);
}

/// Accede alla console e restituisce il cookie `psid`.
pub(crate) async fn operator_cookie(
    ctx: &crate::common::Ctx,
    email: &str,
    password: &str,
) -> String {
    use axum::body::Body;
    use axum::http::{Request, header};
    use tower::ServiceExt;
    let req = Request::post("/api/platform/login")
        .header(header::HOST, format!("{}.localhost:5173", ctx.a))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({"email": email, "password": password}).to_string(),
        ))
        .unwrap();
    let res = ctx.app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), 200);
    res.headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with("psid="))
        .map(|v| v.split(';').next().unwrap().to_owned())
        .expect("cookie della console")
}

/// Un accesso fallito dall'indirizzo dato.
async fn failed_login(ctx: &crate::common::Ctx, slug: &str, email: &str, ip: &str) {
    use axum::body::Body;
    use axum::http::{Request, header};
    use tower::ServiceExt;
    let req = Request::post("/api/auth/login")
        .header(header::HOST, format!("{slug}.localhost:5173"))
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-forwarded-for", ip)
        .body(Body::from(
            json!({"email": email, "password": "indovinata"}).to_string(),
        ))
        .unwrap();
    let res = ctx.app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), 401);
}

#[laravel::test]
async fn accessi_falliti_sulla_piattaforma(app: laravel::Application) {
    let ctx = setup(&app).await;
    let third = format!("test-c-{:08x}", rand::random::<u32>());
    app::seed::tenant_with_account(&ctx.owner, &third, "carla@example.org", "password-di-c")
        .await
        .unwrap();
    // un indirizzo prova le stesse credenziali su tre enti; un altro sbaglia la sua password
    // unico fra un giro di test e l'altro: lo storico della piattaforma resta per un'ora
    let spray = format!(
        "2001:db8::{:x}:{:x}",
        rand::random::<u16>(),
        rand::random::<u16>()
    );
    for (slug, email) in [
        (&ctx.a, "anna@example.org"),
        (&ctx.b, "bruno@example.org"),
        (&third, "carla@example.org"),
    ] {
        failed_login(&ctx, slug, email, &spray).await;
    }
    failed_login(&ctx, &ctx.a, "anna@example.org", "198.51.100.77").await;
    // l'accesso riuscito toglie i tentativi dell'ente, non lo storico della piattaforma
    login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();

    let email = format!("op-{}@piattaforma.example", uuid::Uuid::new_v4().simple());
    sqlx::query("insert into platform.operator (email, name, password_hash) values ($1, 'Olga Supporto', $2)")
        .bind(&email)
        .bind(app::auth::hash_password("password-dell-operatore").await.unwrap())
        .execute(&ctx.owner)
        .await
        .unwrap();
    let jar = operator_cookie(&ctx, &email, "password-dell-operatore").await;
    let r = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/platform/login-failures?hours=1",
        Some(&jar),
        None,
    )
    .await;
    assert_eq!(r.status, 200);
    let ip = r.body["by_ip"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["ip"] == spray.as_str())
        .unwrap()
        .clone();
    assert_eq!(
        (ip["tenants"].as_i64(), ip["alert"].as_bool()),
        (Some(3), Some(true)),
        "{ip}"
    );
    let a = r.body["by_tenant"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["slug"] == ctx.a.as_str())
        .unwrap()
        .clone();
    assert_eq!(
        (
            a["failures"].as_i64(),
            a["accounts"].as_i64(),
            a["ips"].as_i64()
        ),
        (Some(2), Some(1), Some(2))
    );
    assert!(
        !r.body.to_string().contains("anna@example.org"),
        "le email non escono"
    );
    assert_eq!(
        send(
            &ctx.app,
            "GET",
            &ctx.a,
            "/api/platform/login-failures",
            None,
            None
        )
        .await
        .status,
        401
    );
}

//! Console della piattaforma: lo stato degli enti e gli accessi falliti; l'operatore non entra
//! negli enti.

use crate::common::{login, send, setup};
use crate::offerte::{call, ok};
use serde_json::json;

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
    let id: uuid::Uuid = ctx.tenant(&ctx.a).await;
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

/// Una richiesta alla console: stato, corpo e il nuovo cookie `psid`, se la risposta ne dà uno.
pub(crate) async fn console_call(
    ctx: &crate::common::Ctx,
    method: &str,
    path: &str,
    psid: Option<&str>,
    body: Option<serde_json::Value>,
) -> (u16, serde_json::Value, Option<String>) {
    use axum::body::Body;
    use axum::http::{Request, header};
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let mut req = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, format!("{}.localhost:5173", ctx.a));
    if let Some(c) = psid {
        req = req.header(header::COOKIE, c);
    }
    let req = match body {
        Some(b) => req
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b.to_string())),
        None => req.body(Body::empty()),
    }
    .unwrap();
    let res = ctx.app.clone().oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let cookie = res
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with("psid=") && !v.starts_with("psid=;"))
        .map(|v| v.split(';').next().unwrap().to_owned());
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, body, cookie)
}

/// Il codice dell'app a `offset` intervalli da adesso.
pub(crate) fn totp_code(secret_base32: &str, offset: i64) -> String {
    let secret = totp_rs::Secret::Encoded(secret_base32.to_owned())
        .to_bytes()
        .unwrap();
    let totp =
        totp_rs::TOTP::new(totp_rs::Algorithm::SHA1, 6, 1, 30, secret, None, "x".into()).unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    totp.generate((now + offset * 30) as u64)
}

/// Un nuovo operatore, senza verifica in due passaggi; restituisce l'email.
pub(crate) async fn new_operator(ctx: &crate::common::Ctx, password: &str) -> String {
    let email = format!("op-{}@piattaforma.example", uuid::Uuid::new_v4().simple());
    sqlx::query("insert into platform.operator (email, name, password_hash) values ($1, 'Olga Supporto', $2)")
        .bind(&email)
        .bind(app::auth::hash_password(password).await.unwrap())
        .execute(&ctx.owner)
        .await
        .unwrap();
    email
}

/// Accede alla console di un operatore nuovo attivando la verifica in due passaggi; restituisce
/// il cookie `psid` della sessione completa e il segreto.
pub(crate) async fn operator_session(
    ctx: &crate::common::Ctx,
    email: &str,
    password: &str,
) -> (String, String) {
    let (status, body, setup) = console_call(
        ctx,
        "POST",
        "/api/platform/login",
        None,
        Some(json!({"email": email, "password": password})),
    )
    .await;
    assert_eq!(
        (status, body["stage"].as_str()),
        (200, Some("setup")),
        "{body}"
    );
    let setup = setup.expect("cookie della console");
    let (status, body, _) =
        console_call(ctx, "GET", "/api/platform/2fa/setup", Some(&setup), None).await;
    assert_eq!(status, 200, "{body}");
    let secret = body["secret"].as_str().unwrap().to_owned();
    let (status, body, active) = console_call(
        ctx,
        "POST",
        "/api/platform/2fa/confirmation",
        Some(&setup),
        Some(json!({"code": totp_code(&secret, 0)})),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    (active.expect("cookie della sessione completa"), secret)
}

/// Accede alla console (con la verifica in due passaggi) e restituisce il cookie `psid`.
pub(crate) async fn operator_cookie(
    ctx: &crate::common::Ctx,
    email: &str,
    password: &str,
) -> String {
    operator_session(ctx, email, password).await.0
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
    app::seed::tenant_with_account(&third, "carla@example.org", "password-di-c")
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

//! Reimpostazione della password, link di accesso, inviti, limitazione dei tentativi e invio
//! delle email dal worker.

use crate::common::{Ctx, login, send, setup};
use app::tenancy::begin;
use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

async fn tenant_id(ctx: &Ctx, slug: &str) -> Uuid {
    sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(slug)
        .fetch_one(&ctx.owner)
        .await
        .unwrap()
}

/// Ultimo messaggio accodato all'indirizzo, con il token del link (prima che il worker lo tolga).
pub(crate) async fn last_message(ctx: &Ctx, slug: &str, to: &str) -> Option<(String, Value)> {
    let mut tx = begin(&ctx.pool, tenant_id(ctx, slug).await).await.unwrap();
    sqlx::query_as("select template, payload from message where recipient = $1 order by queued_at desc limit 1")
        .bind(to)
        .fetch_optional(&mut *tx)
        .await
        .unwrap()
}

pub(crate) fn token(payload: &Value) -> String {
    let link = payload["secret_link"].as_str().expect("link nel payload");
    link.split("token=").nth(1).unwrap().to_owned()
}

async fn post(
    ctx: &Ctx,
    slug: &str,
    path: &str,
    cookie: Option<&str>,
    body: Value,
) -> crate::common::Resp {
    send(&ctx.app, "POST", slug, path, cookie, Some(body)).await
}

#[laravel::test]
async fn reimpostazione_della_password(app: laravel::Application) {
    let ctx = setup(&app).await;
    let old = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();

    // un'email senza account riceve la stessa risposta, ma nessun messaggio
    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/password-reset",
        None,
        json!({ "email": "nessuno@example.org" }),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert!(
        last_message(&ctx, &ctx.a, "nessuno@example.org")
            .await
            .is_none()
    );

    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/password-reset",
        None,
        json!({ "email": "ANNA@example.org" }),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let (template, payload) = last_message(&ctx, &ctx.a, "anna@example.org")
        .await
        .unwrap();
    assert_eq!(template, "auth-password-reset");
    let link = payload["secret_link"].as_str().unwrap();
    assert!(
        link.starts_with(&format!(
            "http://{}.localhost:5173/reimposta-password?token=",
            ctx.a
        )),
        "{link}"
    );
    let token = token(&payload);

    // lo stesso token non vale su un altro ente
    let res = post(
        &ctx,
        &ctx.b,
        "/api/auth/password-reset/confirm",
        None,
        json!({ "token": token, "password": "nuova-password-1" }),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "auth.token_invalid");

    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/password-reset/confirm",
        None,
        json!({ "token": token, "password": "corta" }),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "auth.password_too_short");

    // una passkey aggiunta da chi aveva rubato la sessione
    let tenant: uuid::Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let passkeys = "select count(*) from account_passkey k join account a on a.id = k.account_id
                    where a.email = 'anna@example.org'";
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    sqlx::query(
        "insert into account_passkey (account_id, credential_id, credential, name)
         select id, '\\x01', '{}', 'Intruso' from account where email = 'anna@example.org'",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();

    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/password-reset/confirm",
        None,
        json!({ "token": token, "password": "nuova-password-1" }),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    let left: i64 = sqlx::query_scalar(passkeys)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(left, 0, "la nuova password chiude anche le passkey");
    drop(tx);

    // le sessioni aperte si chiudono, la vecchia password non vale, il token non si riusa
    let me = send(&ctx.app, "GET", &ctx.a, "/api/me", Some(&old), None).await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        login(&ctx.app, &ctx.a, "anna@example.org", "nuova-password-1")
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/password-reset/confirm",
        None,
        json!({ "token": token, "password": "altra-password-2" }),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "auth.token_invalid");
}

#[laravel::test]
async fn link_di_accesso_monouso(app: laravel::Application) {
    let ctx = setup(&app).await;
    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/magic-link",
        None,
        json!({ "email": "anna@example.org" }),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let (template, payload) = last_message(&ctx, &ctx.a, "anna@example.org")
        .await
        .unwrap();
    assert_eq!(template, "auth-magic-link");
    let token = token(&payload);

    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/magic-link/confirm",
        None,
        json!({ "token": token }),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let cookie = res.session_cookie.expect("sessione aperta");
    let me = send(&ctx.app, "GET", &ctx.a, "/api/me", Some(&cookie), None).await;
    assert_eq!(me.body["email"], "anna@example.org");

    let again = post(
        &ctx,
        &ctx.a,
        "/api/auth/magic-link/confirm",
        None,
        json!({ "token": token }),
    )
    .await;
    assert_eq!(again.body["error"]["code"], "auth.token_invalid");
}

#[laravel::test]
async fn troppe_richieste_di_email_non_mandano_altre_email(app: laravel::Application) {
    let ctx = setup(&app).await;
    for _ in 0..5 {
        post(
            &ctx,
            &ctx.a,
            "/api/auth/magic-link",
            None,
            json!({ "email": "anna@example.org" }),
        )
        .await;
    }
    let mut tx = begin(&ctx.pool, tenant_id(&ctx, &ctx.a).await)
        .await
        .unwrap();
    let sent: i64 =
        sqlx::query_scalar("select count(*) from message where recipient = 'anna@example.org'")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    assert_eq!(sent, 3);
}

#[laravel::test]
async fn invito_e_attivazione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let mut tx = begin(&ctx.pool, tenant_id(&ctx, &ctx.a).await)
        .await
        .unwrap();
    let person: Uuid = sqlx::query_scalar("insert into person (first_name, last_name, email) values ('Carla', 'Verdi', 'carla@example.org') returning id")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    let no_email: Uuid = sqlx::query_scalar(
        "insert into person (first_name, last_name) values ('Dario', 'Neri') returning id",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();

    let res = post(
        &ctx,
        &ctx.a,
        "/api/accounts/invitations",
        Some(&admin),
        json!({ "person_id": no_email }),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "person.without_email");
    // una persona di un altro ente non esiste
    let res = post(
        &ctx,
        &ctx.b,
        "/api/accounts/invitations",
        Some(
            &login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
                .await
                .session_cookie
                .unwrap(),
        ),
        json!({ "person_id": person }),
    )
    .await;
    assert_eq!(res.status, StatusCode::NOT_FOUND);

    let res = post(
        &ctx,
        &ctx.a,
        "/api/accounts/invitations",
        Some(&admin),
        json!({ "person_id": person }),
    )
    .await;
    assert_eq!(res.status, StatusCode::CREATED, "{:?}", res.body);
    let (template, payload) = last_message(&ctx, &ctx.a, "carla@example.org")
        .await
        .unwrap();
    assert_eq!(template, "auth-invite");
    assert_eq!(payload["name"], "Carla");

    // prima di accettare non si entra
    assert_eq!(
        login(&ctx.app, &ctx.a, "carla@example.org", "password-di-carla")
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/invitation/accept",
        None,
        json!({ "token": token(&payload), "password": "password-di-carla" }),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let carla = res.session_cookie.expect("entra subito");

    // Carla non ha ruoli: non può invitare; un secondo invito per lei è un conflitto
    let res = post(
        &ctx,
        &ctx.a,
        "/api/accounts/invitations",
        Some(&carla),
        json!({ "person_id": no_email }),
    )
    .await;
    assert_eq!(
        (res.status, res.body["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("auth.forbidden"))
    );
    let res = post(
        &ctx,
        &ctx.a,
        "/api/accounts/invitations",
        Some(&admin),
        json!({ "person_id": person }),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "account.already_active");

    let mut tx = begin(&ctx.pool, tenant_id(&ctx, &ctx.a).await)
        .await
        .unwrap();
    let events: Vec<String> = sqlx::query_scalar(
        "select type from domain_event where subject_table = 'account' order by occurred_at",
    )
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    assert_eq!(events, ["account.invited", "account.activated"]);
}

#[laravel::test]
async fn troppi_accessi_falliti_bloccano_l_email(app: laravel::Application) {
    let ctx = setup(&app).await;
    for _ in 0..5 {
        assert_eq!(
            login(&ctx.app, &ctx.a, "anna@example.org", "sbagliata")
                .await
                .status,
            StatusCode::UNAUTHORIZED
        );
    }
    let res = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a").await;
    assert_eq!(
        (res.status, res.body["error"]["code"].as_str()),
        (
            StatusCode::TOO_MANY_REQUESTS,
            Some("auth.too_many_attempts")
        )
    );
    // la stessa email in un altro ente non è bloccata
    assert_eq!(
        login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
            .await
            .status,
        StatusCode::NO_CONTENT
    );
}

#[laravel::test]
async fn il_worker_invia_e_toglie_il_link_dal_database(app: laravel::Application) {
    let ctx = setup(&app).await;
    post(
        &ctx,
        &ctx.a,
        "/api/auth/magic-link",
        None,
        json!({ "email": "anna@example.org" }),
    )
    .await;
    // il job accodato, eseguito qui
    let tenant = tenant_id(&ctx, &ctx.a).await;
    crate::common::send_queued(&ctx, tenant).await;
    let mut tx = begin(&ctx.pool, tenant_id(&ctx, &ctx.a).await)
        .await
        .unwrap();
    let (status, payload): (String, Value) =
        sqlx::query_as("select status, payload from message where recipient = 'anna@example.org'")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    assert_eq!(status, "sent");
    assert_eq!(payload["name"], "Admin");
    assert!(
        payload.get("secret_link").is_none(),
        "il link con il token non resta nel database"
    );
}

/// Dietro il proxy fidato vale l'ultimo indirizzo di `X-Forwarded-For`: quelli prima li scrive il client.
#[laravel::test]
async fn ip_del_client_dal_proxy_fidato(app: laravel::Application) {
    use axum::body::Body;
    use axum::http::{Request, header};
    use tower::ServiceExt;

    let ctx = setup(&app).await;
    let attempt = |password: &'static str| {
        Request::post("/api/auth/login")
            .header(header::HOST, format!("{}.localhost", ctx.a))
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-forwarded-for", "10.9.9.9, 198.51.100.7")
            .body(Body::from(
                json!({"email": "anna@example.org", "password": password}).to_string(),
            ))
            .unwrap()
    };
    let res = ctx.app.clone().oneshot(attempt("sbagliata")).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    let mut tx = begin(&ctx.pool, tenant_id(&ctx, &ctx.a).await)
        .await
        .unwrap();
    let ip: String = sqlx::query_scalar("select host(ip) from login_attempt")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(ip, "198.51.100.7");
    drop(tx);

    let res = ctx
        .app
        .clone()
        .oneshot(attempt("password-di-a"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let mut tx = begin(&ctx.pool, tenant_id(&ctx, &ctx.a).await)
        .await
        .unwrap();
    // l'IP del client nella riga di audit dell'accesso
    let ip: String = sqlx::query_scalar(
        "select host(ip) from audit_log where action = 'login' order by at desc limit 1",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(ip, "198.51.100.7");
}

#[laravel::test]
async fn una_password_di_prima_vale_e_diventa_bcrypt(app: laravel::Application) {
    let ctx = setup(&app).await;
    let tenant = tenant_id(&ctx, &ctx.a).await;
    // l'hash di prima di Laravel (argon2), per la stessa password
    let salt = argon2::password_hash::SaltString::from_b64("c2FsZS1kaS1wcm92YQ").unwrap();
    let old =
        argon2::PasswordHasher::hash_password(&argon2::Argon2::default(), b"password-di-a", &salt)
            .unwrap()
            .to_string();
    let mut tx = begin(&ctx.pool, tenant).await.unwrap();
    sqlx::query("update account set password_hash = $1 where email = 'anna@example.org'")
        .bind(&old)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let res = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a").await;
    assert_eq!(res.status, StatusCode::NO_CONTENT, "{}", res.body);
    let mut tx = begin(&ctx.pool, tenant).await.unwrap();
    let now: String =
        sqlx::query_scalar("select password_hash from account where email = 'anna@example.org'")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    drop(tx);
    assert!(now.starts_with("$2"), "rifatto in bcrypt: {now}");
    // e la password vale ancora, ora col nuovo hash
    let again = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a").await;
    assert_eq!(again.status, StatusCode::NO_CONTENT);
    let wrong = login(&ctx.app, &ctx.a, "anna@example.org", "sbagliata").await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
}

#[laravel::test]
async fn le_rotte_pubbliche_non_aprono_sessioni(app: laravel::Application) {
    use tower::ServiceExt;
    let ctx = setup(&app).await;
    // i widget stanno nei siti degli enti: niente cookie né righe in `sessions` per chi li apre
    let offers = ctx
        .app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/public/offers")
                .header("host", format!("{}.localhost:5173", ctx.a))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(offers.status(), StatusCode::OK);
    assert!(offers.headers().get("set-cookie").is_none());
    // la sessione invece parte per l'accesso
    let login = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a").await;
    assert!(login.session_cookie.is_some());
}

/// L'accesso vuole un corpo JSON: un modulo (anche di un altro sito) non apre la sessione.
#[laravel::test]
async fn l_accesso_vuole_il_json(app: laravel::Application) {
    use axum::body::Body;
    use axum::http::{Request, header};
    use tower::ServiceExt;

    let ctx = setup(&app).await;
    let form = Request::post("/api/auth/login")
        .header(header::HOST, format!("{}.localhost", ctx.a))
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(
            "email=anna%40example.org&password=password-di-a",
        ))
        .unwrap();
    let res = ctx.app.clone().oneshot(form).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    // il cookie della sessione c'è sempre, ma non porta nessun accesso
    let cookie = res
        .headers()
        .get(header::SET_COOKIE)
        .and_then(|c| c.to_str().ok())
        .and_then(|c| c.split(';').next())
        .unwrap_or_default()
        .to_owned();
    let me = send(&ctx.app, "GET", &ctx.a, "/api/me", Some(&cookie), None).await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED);
}

/// Con la sessione, le scritture vogliono un corpo JSON e il metodo non si cambia con `_method`:
/// un modulo di un'altra pagina dello stesso sito non crea né cancella nulla.
#[laravel::test]
async fn le_scritture_vogliono_il_json_e_niente_method(app: laravel::Application) {
    use axum::body::Body;
    use axum::http::{Request, header};
    use tower::ServiceExt;

    let ctx = setup(&app).await;
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let host = format!("{}.localhost", ctx.a);
    let post = |path: &str, content_type: &str, body: &'static str| {
        Request::post(path)
            .header(header::HOST, &host)
            .header(header::COOKIE, &cookie)
            .header(header::CONTENT_TYPE, content_type)
            .body(Body::from(body))
            .unwrap()
    };

    for content_type in ["application/x-www-form-urlencoded", "text/plain"] {
        let res = ctx
            .app
            .clone()
            .oneshot(post(
                "/api/persons",
                content_type,
                "first_name=Teo&last_name=Lago",
            ))
            .await
            .unwrap();
        assert_eq!(
            res.status(),
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "{content_type}"
        );
    }

    let person = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/persons",
        Some(&cookie),
        Some(json!({"first_name": "Teo", "last_name": "Lago"})),
    )
    .await;
    assert_eq!(person.status, StatusCode::CREATED);
    let path = format!("/api/persons/{}", person.body["id"].as_str().unwrap());
    let spoofed = ctx
        .app
        .clone()
        .oneshot(post(
            &format!("{path}?_method=DELETE"),
            "application/x-www-form-urlencoded",
            "_method=DELETE",
        ))
        .await
        .unwrap();
    assert_eq!(spoofed.status(), StatusCode::METHOD_NOT_ALLOWED);
    let still = send(&ctx.app, "GET", &ctx.a, &path, Some(&cookie), None).await;
    assert_eq!(still.status, StatusCode::OK);
}

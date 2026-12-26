//! Reimpostazione della password, link di accesso, inviti, limitazione dei tentativi e invio
//! delle email dal worker.

use crate::common::{Ctx, login, send, setup};
use app::models::{Account, AccountPasskey, Message, Person};
use app::sql::{self, Fetch as _};
use app::tenancy;
use axum::http::StatusCode;
use laravel::db::values;
use laravel::model::create;
use serde_json::{Value, json};
use uuid::Uuid;

async fn tenant_id(ctx: &Ctx, slug: &str) -> Uuid {
    ctx.tenant(slug).await
}

/// Ultimo messaggio accodato all'indirizzo, con il token del link (prima che il worker lo tolga).
pub(crate) async fn last_message(ctx: &Ctx, slug: &str, to: &str) -> Option<(String, Value)> {
    tenancy::run(tenant_id(ctx, slug).await, async || {
        let last = Message::query()
            .filter(Message::recipient.eq(to))
            .order_by(Message::queued_at.desc())
            .first()
            .await?;
        Ok::<_, laravel::Error>(last.map(|m| (m.template, m.payload)))
    })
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
        "/api/auth/password-reset/confirmation",
        None,
        json!({ "token": token, "password": "nuova-password-1" }),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "auth.token_invalid");

    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/password-reset/confirmation",
        None,
        json!({ "token": token, "password": "corta" }),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "auth.password_too_short");

    // una passkey aggiunta da chi aveva rubato la sessione
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let passkeys = "select count(*) from account_passkey k join account a on a.id = k.account_id
                    where a.email = 'anna@example.org'";
    tenancy::run(tenant, async || {
        let anna = Account::query()
            .filter(Account::email.eq("anna@example.org"))
            .first_or_fail()
            .await?;
        create!(AccountPasskey {
            account_id: anna.id,
            credential_id: vec![1u8],
            credential: json!({}),
            name: "Intruso",
        })
        .await
    })
    .await
    .unwrap();

    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/password-reset/confirmation",
        None,
        json!({ "token": token, "password": "nuova-password-1" }),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let left: i64 = tenancy::run(tenant, async || sql::query(passkeys).scalar_one().await)
        .await
        .unwrap();
    assert_eq!(left, 0, "la nuova password chiude anche le passkey");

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
        "/api/auth/password-reset/confirmation",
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
        "/api/auth/magic-link/confirmation",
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
        "/api/auth/magic-link/confirmation",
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
    let sent = tenancy::run(tenant_id(&ctx, &ctx.a).await, async || {
        Message::query()
            .filter(Message::recipient.eq("anna@example.org"))
            .count()
            .await
    })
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
    let (person, no_email): (Uuid, Uuid) =
        tenancy::run(tenant_id(&ctx, &ctx.a).await, async || {
            let carla = create!(Person::factory() {
                first_name: "Carla",
                last_name: "Verdi",
                email: "carla@example.org",
            })
            .await?;
            let dario =
                create!(Person::factory() { first_name: "Dario", last_name: "Neri" }).await?;
            Ok::<_, laravel::Error>((carla.id, dario.id))
        })
        .await
        .unwrap();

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
        "/api/auth/invitation/acceptance",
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

    let events: Vec<String> = tenancy::run(tenant_id(&ctx, &ctx.a).await, async || {
        sql::query(
            "select type from domain_event where subject_table = 'account' order by occurred_at",
        )
        .scalar_all()
        .await
    })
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

/// Il blocco vale per email e IP: chi sbaglia da un indirizzo non chiude fuori il titolare dagli
/// altri; oltre un tetto più alto per la sola email si ferma anche un attacco da molti indirizzi.
#[laravel::test]
async fn il_blocco_e_per_email_e_ip_con_un_tetto_per_email(app: laravel::Application) {
    use axum::body::Body;
    use axum::http::{Request, header};
    use tower::ServiceExt;

    let ctx = setup(&app).await;
    let attempt = |ip: &'static str, password: &'static str| {
        let req = Request::post("/api/auth/login")
            .header(header::HOST, format!("{}.localhost", ctx.a))
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-forwarded-for", ip)
            .body(Body::from(
                json!({"email": "anna@example.org", "password": password}).to_string(),
            ))
            .unwrap();
        let app = ctx.app.clone();
        async move { app.oneshot(req).await.unwrap().status() }
    };
    for _ in 0..5 {
        assert_eq!(
            attempt("198.51.100.7", "sbagliata").await,
            StatusCode::UNAUTHORIZED
        );
    }
    assert_eq!(
        attempt("198.51.100.7", "password-di-a").await,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        attempt("203.0.113.9", "password-di-a").await,
        StatusCode::NO_CONTENT
    );

    // 50 falliti in tutto da altri indirizzi: bloccato anche un indirizzo nuovo (senza IP qui:
    // lo storico della piattaforma li terrebbe un'ora fra gli indirizzi della console)
    tenancy::run(tenant_id(&ctx, &ctx.a).await, async || {
        sql::query(
            "insert into login_attempt (email, ip)
             select 'anna@example.org', null from generate_series(1, 50)",
        )
        .insert()
        .await
    })
    .await
    .unwrap();
    assert_eq!(
        attempt("203.0.113.10", "password-di-a").await,
        StatusCode::TOO_MANY_REQUESTS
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
    crate::common::send_queued(tenant).await;
    let sent = tenancy::run(tenant_id(&ctx, &ctx.a).await, async || {
        Message::query()
            .filter(Message::recipient.eq("anna@example.org"))
            .first_or_fail()
            .await
    })
    .await
    .unwrap();
    let (status, payload) = (sent.status, sent.payload);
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
    let ip: String = tenancy::run(tenant_id(&ctx, &ctx.a).await, async || {
        sql::query("select ip from login_attempt")
            .scalar_one()
            .await
    })
    .await
    .unwrap();
    assert_eq!(ip, "198.51.100.7");

    let res = ctx
        .app
        .clone()
        .oneshot(attempt("password-di-a"))
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    // l'IP del client nella riga di audit dell'accesso
    let ip: String = tenancy::run(tenant_id(&ctx, &ctx.a).await, async || {
        sql::query("select ip from audit_log where action = 'login' order by at desc limit 1")
            .scalar_one()
            .await
    })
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
    tenancy::run(tenant, async || {
        Account::query()
            .filter(Account::email.eq("anna@example.org"))
            .update_values(values! { password_hash: old.as_str() })
            .await
    })
    .await
    .unwrap();

    let wrong = login(&ctx.app, &ctx.a, "anna@example.org", "sbagliata").await;
    assert_eq!(wrong.status, StatusCode::UNAUTHORIZED);
    let res = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a").await;
    assert_eq!(res.status, StatusCode::NO_CONTENT, "{}", res.body);
    let now: String = tenancy::run(tenant, async || {
        sql::query("select password_hash from account where email = 'anna@example.org'")
            .scalar_one()
            .await
    })
    .await
    .unwrap();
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
    // e nemmeno una richiesta anonima a una rotta con l'accesso
    let anonymous = ctx
        .app
        .clone()
        .oneshot(
            axum::http::Request::get("/api/me")
                .header("host", format!("{}.localhost:5173", ctx.a))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    assert!(anonymous.headers().get("set-cookie").is_none());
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

/// Ciò che non c'è risponde 404 `not_found`: un metodo che la rotta non ha, le righe di una
/// persona, offerta o lista che non esiste (non una lista vuota), un elenco fuori catalogo.
#[laravel::test]
async fn cio_che_non_c_e_e_un_404(app: laravel::Application) {
    let ctx = setup(&app).await;
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = uuid::Uuid::new_v4();
    // `/api/spaces/{space}` ha solo PUT, `/api/me` non ha DELETE
    let cases = [
        ("GET", format!("/api/spaces/{id}")),
        ("DELETE", "/api/me".to_owned()),
        ("GET", format!("/api/persons/{id}/charges")),
        ("GET", format!("/api/persons/{id}/timeline")),
        ("GET", format!("/api/offers/{id}/schedules")),
        ("GET", format!("/api/checkin-lists/{id}/accesses")),
        ("GET", "/api/lists/non-esiste/preview".to_owned()),
    ];
    for (method, path) in &cases {
        let res = send(&ctx.app, method, &ctx.a, path, Some(&cookie), None).await;
        assert_eq!(res.status, StatusCode::NOT_FOUND, "{method} {path}");
        assert_eq!(res.body["error"]["code"], "not_found", "{method} {path}");
    }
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
    // la rotta non ha POST: come una rotta che non c'è
    assert_eq!(spoofed.status(), StatusCode::NOT_FOUND);
    let still = send(&ctx.app, "GET", &ctx.a, &path, Some(&cookie), None).await;
    assert_eq!(still.status, StatusCode::OK);
}

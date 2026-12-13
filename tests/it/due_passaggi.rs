//! Verifica in due passaggi: obbligo per chi ha un ruolo, attivazione, secondo passaggio
//! dell'accesso, codici di recupero, codici non riusabili, segreto cifrato per ente.

use app::sql::{self, Fetch as _};
use app::tenancy;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::common::{Ctx, login, send, setup};
use axum::http::StatusCode;
use serde_json::{Value, json};
use totp_rs::{Algorithm, Secret, TOTP};

async fn post(
    ctx: &Ctx,
    slug: &str,
    path: &str,
    cookie: Option<&str>,
    body: Value,
) -> crate::common::Resp {
    send(&ctx.app, "POST", slug, path, cookie, Some(body)).await
}

fn code_at(secret_base32: &str, offset_steps: u64) -> String {
    let secret = Secret::Encoded(secret_base32.to_owned())
        .to_bytes()
        .unwrap();
    let totp = TOTP::new(Algorithm::SHA1, 6, 1, 30, secret, None, "x".into()).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    totp.generate(now + offset_steps * 30)
}

#[laravel::test]
async fn obbligo_attivazione_e_accesso_in_due_passaggi(app: laravel::Application) {
    let ctx = setup(&app).await;
    sqlx::query("update platform.tenant set require_staff_2fa = true where slug = $1")
        .bind(&ctx.a)
        .execute(&ctx.owner)
        .await
        .unwrap();
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();

    // con un ruolo e senza 2FA si può solo attivarla
    let me = send(&ctx.app, "GET", &ctx.a, "/api/me", Some(&cookie), None).await;
    assert_eq!(me.body["two_factor_setup_required"], true);
    let res = post(
        &ctx,
        &ctx.a,
        "/api/accounts/invitations",
        Some(&cookie),
        json!({ "person_id": uuid::Uuid::nil() }),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "auth.two_factor_setup_required");

    let setup = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/auth/2fa/setup",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(setup.status, StatusCode::OK);
    let secret = setup.body["secret"].as_str().unwrap().to_owned();
    assert!(
        setup.body["otpauth_url"]
            .as_str()
            .unwrap()
            .starts_with("otpauth://totp/")
    );
    assert!(setup.body["qr_svg"].as_str().unwrap().contains("<svg"));

    // il segreto nel database è cifrato con la chiave dell'ente
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let stored = tenancy::run(tenant, async || {
        let stored: Vec<u8> = sql::query(
            "select totp_secret_enc from account where lower(email) = 'anna@example.org'",
        )
        .scalar_one()
        .await?;
        Ok::<_, laravel::Error>(stored)
    })
    .await
    .unwrap();
    let keys: i64 =
        sqlx::query_scalar("select count(*) from platform.tenant_key where tenant_id = $1")
            .bind(tenant)
            .fetch_one(&ctx.owner)
            .await
            .unwrap();
    let raw = Secret::Encoded(secret.clone()).to_bytes().unwrap();
    assert!(
        !stored.windows(raw.len()).any(|w| w == raw.as_slice()),
        "segreto in chiaro nel database"
    );
    assert_eq!(keys, 1);

    let wrong = post(
        &ctx,
        &ctx.a,
        "/api/auth/2fa/activation",
        Some(&cookie),
        json!({ "code": "000000" }),
    )
    .await;
    assert_eq!(wrong.body["error"]["code"], "auth.invalid_code");
    // lo stesso codice serve dopo per provare che non vale due volte (anche se il passo cambia)
    let used = code_at(&secret, 0);
    let enabled = post(
        &ctx,
        &ctx.a,
        "/api/auth/2fa/activation",
        Some(&cookie),
        json!({ "code": used }),
    )
    .await;
    assert_eq!(enabled.status, StatusCode::OK, "{:?}", enabled.body);
    let recovery: Vec<String> =
        serde_json::from_value(enabled.body["recovery_codes"].clone()).unwrap();
    assert_eq!(recovery.len(), 10);

    // ora l'API risponde normalmente; la 2FA obbligatoria non si disattiva
    let me = send(&ctx.app, "GET", &ctx.a, "/api/me", Some(&cookie), None).await;
    assert_eq!(
        (
            me.body["two_factor_enabled"].as_bool(),
            me.body["two_factor_setup_required"].as_bool()
        ),
        (Some(true), Some(false))
    );
    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/2fa/deactivation",
        Some(&cookie),
        json!({ "code": recovery[9] }),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "auth.two_factor_mandatory");

    // accesso: dopo la password serve il codice
    let first = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a").await;
    assert_eq!(first.status, StatusCode::ACCEPTED);
    crate::common::assert_guest(&ctx, &ctx.a, first.session_cookie.as_deref()).await;
    let challenge = first.body["challenge"].as_str().unwrap().to_owned();

    // la sfida non vale su un altro ente; un codice già usato non vale di nuovo
    let res = post(
        &ctx,
        &ctx.b,
        "/api/auth/2fa/verification",
        None,
        json!({ "challenge": challenge, "code": code_at(&secret, 1) }),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "auth.token_invalid");
    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/2fa/verification",
        None,
        json!({ "challenge": challenge, "code": used }),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "auth.invalid_code");

    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/2fa/verification",
        None,
        json!({ "challenge": challenge, "code": code_at(&secret, 1) }),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT, "{:?}", res.body);
    assert!(res.session_cookie.is_some());
    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/2fa/verification",
        None,
        json!({ "challenge": challenge, "code": recovery[0] }),
    )
    .await;
    assert_eq!(
        res.body["error"]["code"], "auth.token_invalid",
        "la sfida vale una volta"
    );

    // codice di recupero: vale una sola volta, anche scritto in maiuscolo e senza trattino
    let challenge = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .body["challenge"]
        .as_str()
        .unwrap()
        .to_owned();
    let typed = recovery[0].to_uppercase().replace('-', " ");
    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/2fa/verification",
        None,
        json!({ "challenge": challenge, "code": typed }),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let challenge = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .body["challenge"]
        .as_str()
        .unwrap()
        .to_owned();
    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/2fa/verification",
        None,
        json!({ "challenge": challenge, "code": recovery[0] }),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "auth.invalid_code");
    let status = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/auth/2fa",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(status.body["recovery_codes_left"], 9);

    // il link di accesso prova solo la casella di posta: serve anche il codice
    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/magic-link",
        None,
        json!({ "email": "anna@example.org" }),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let (_, payload) = crate::accesso::last_message(&ctx, &ctx.a, "anna@example.org")
        .await
        .unwrap();
    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/magic-link/confirmation",
        None,
        json!({ "token": crate::accesso::token(&payload) }),
    )
    .await;
    assert_eq!(res.status, StatusCode::ACCEPTED, "{:?}", res.body);
    crate::common::assert_guest(&ctx, &ctx.a, res.session_cookie.as_deref()).await;
    assert!(res.body["challenge"].is_string());

    // i codici sbagliati restano contati anche se la risposta è un errore: poi stop
    let wrong = json!({ "challenge": res.body["challenge"], "code": "sbagliato" });
    for _ in 0..5 {
        post(
            &ctx,
            &ctx.a,
            "/api/auth/2fa/verification",
            None,
            wrong.clone(),
        )
        .await;
    }
    let res = post(&ctx, &ctx.a, "/api/auth/2fa/verification", None, wrong).await;
    assert_eq!(res.body["error"]["code"], "auth.too_many_attempts");
}

#[laravel::test]
async fn senza_obbligo_si_disattiva_con_un_codice(app: laravel::Application) {
    let ctx = setup(&app).await;
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let secret = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/auth/2fa/setup",
        Some(&cookie),
        None,
    )
    .await
    .body["secret"]
        .as_str()
        .unwrap()
        .to_owned();
    post(
        &ctx,
        &ctx.a,
        "/api/auth/2fa/activation",
        Some(&cookie),
        json!({ "code": code_at(&secret, 0) }),
    )
    .await;
    let again = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/auth/2fa/setup",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(
        again.body["error"]["code"],
        "auth.two_factor_already_enabled"
    );

    let res = post(
        &ctx,
        &ctx.a,
        "/api/auth/2fa/deactivation",
        Some(&cookie),
        json!({ "code": code_at(&secret, 1) }),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    assert_eq!(
        login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
            .await
            .status,
        StatusCode::NO_CONTENT
    );
}

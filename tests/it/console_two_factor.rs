//! Verifica in due passaggi obbligatoria per gli operatori della console: attivazione al primo
//! accesso, codice a ogni accesso, codici di recupero, limiti, `operator-add --reset-2fa`.

use crate::common::{Ctx, setup};
use crate::console::{console_call, new_operator, operator_session, totp_code};
use laravel::testing::MakesConsoleRequests;
use serde_json::json;

const PASSWORD: &str = "password-dell-operatore";

async fn login(ctx: &Ctx, email: &str) -> (String, String) {
    let (status, body, cookie) = console_call(
        ctx,
        "POST",
        "/api/platform/login",
        None,
        Some(json!({"email": email, "password": PASSWORD})),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    (cookie.unwrap(), body["stage"].as_str().unwrap().to_owned())
}

async fn code(
    ctx: &Ctx,
    path: &str,
    psid: &str,
    code: &str,
) -> (u16, serde_json::Value, Option<String>) {
    console_call(ctx, "POST", path, Some(psid), Some(json!({ "code": code }))).await
}

#[laravel::test]
async fn senza_verifica_solo_attivazione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let email = new_operator(&ctx, PASSWORD).await;
    let (psid, stage) = login(&ctx, &email).await;
    assert_eq!(stage, "setup");

    // la sessione ristretta vede solo se stessa e la preparazione
    let (status, body, _) = console_call(&ctx, "GET", "/api/platform/me", Some(&psid), None).await;
    assert_eq!((status, body["stage"].as_str()), (200, Some("setup")));
    for path in [
        "/api/platform/tenants",
        "/api/platform/recoveries",
        "/api/platform/login-failures",
    ] {
        let (status, body, _) = console_call(&ctx, "GET", path, Some(&psid), None).await;
        assert_eq!(status, 403, "{path}");
        assert_eq!(body["error"]["code"], "platform.two_factor_required");
    }
    let (status, _, _) = code(&ctx, "/api/platform/2fa/verification", &psid, "123456").await;
    assert_eq!(
        status, 400,
        "niente secondo passaggio senza verifica attiva"
    );

    let (status, setup, _) =
        console_call(&ctx, "GET", "/api/platform/2fa/setup", Some(&psid), None).await;
    assert_eq!(status, 200);
    let secret = setup["secret"].as_str().unwrap().to_owned();
    assert!(setup["qr_svg"].as_str().unwrap().contains("<svg"));
    // di nuovo: lo stesso segreto finché non è confermato
    let (_, again, _) =
        console_call(&ctx, "GET", "/api/platform/2fa/setup", Some(&psid), None).await;
    assert_eq!(again["secret"], secret.as_str());
    // il segreto è cifrato nel database
    let stored: Vec<u8> =
        sqlx::query_scalar("select totp_secret_enc from platform.operator where email = $1")
            .bind(&email)
            .fetch_one(&ctx.owner)
            .await
            .unwrap();
    assert!(!String::from_utf8_lossy(&stored).contains(&secret));

    let wrong = format!(
        "{:06}",
        (totp_code(&secret, 0).parse::<u32>().unwrap() + 1) % 1_000_000
    );
    let (status, body, _) = code(&ctx, "/api/platform/2fa/confirmation", &psid, &wrong).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (400, Some("auth.invalid_code"))
    );
    let (status, body, active) = code(
        &ctx,
        "/api/platform/2fa/confirmation",
        &psid,
        &totp_code(&secret, 0),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["recovery_codes"].as_array().unwrap().len(), 10);
    let active = active.unwrap();

    // la sessione ristretta non vale più; quella nuova apre la console
    let (status, _, _) = console_call(&ctx, "GET", "/api/platform/me", Some(&psid), None).await;
    assert_eq!(status, 401);
    let (status, _, _) =
        console_call(&ctx, "GET", "/api/platform/tenants", Some(&active), None).await;
    assert_eq!(status, 200);
    let (status, _, _) =
        console_call(&ctx, "GET", "/api/platform/2fa/setup", Some(&active), None).await;
    assert_eq!(status, 409, "già attiva");
}

#[laravel::test]
async fn codice_a_ogni_accesso_e_codici_di_recupero(app: laravel::Application) {
    let ctx = setup(&app).await;
    let email = new_operator(&ctx, PASSWORD).await;
    let (_, secret) = operator_session(&ctx, &email, PASSWORD).await;
    let recovery: Vec<String> = {
        // i codici di recupero si leggono solo alla conferma: qui se ne fanno di noti
        let codes = vec!["abcde-fghjk".to_owned(), "mnpqr-stuvw".to_owned()];
        let hashes: Vec<String> = codes
            .iter()
            .map(|c| {
                use sha2::Digest;
                sha2::Sha256::digest(c.replace('-', "").as_bytes())
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect()
            })
            .collect();
        sqlx::query("update platform.operator set recovery_code_hashes = $2 where email = $1")
            .bind(&email)
            .bind(json!(hashes))
            .execute(&ctx.owner)
            .await
            .unwrap();
        codes
    };

    // la password da sola non basta
    let (psid, stage) = login(&ctx, &email).await;
    assert_eq!(stage, "challenge");
    let (status, body, _) =
        console_call(&ctx, "GET", "/api/platform/tenants", Some(&psid), None).await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (403, Some("platform.two_factor_required"))
    );
    let (status, _, _) =
        console_call(&ctx, "GET", "/api/platform/2fa/setup", Some(&psid), None).await;
    assert_eq!(status, 409);
    let (status, _, _) = code(&ctx, "/api/platform/2fa/verification", &psid, "000000").await;
    assert_eq!(status, 400);
    // il codice dell'intervallo dopo quello della conferma
    let next = totp_code(&secret, 1);
    let (status, body, active) = code(&ctx, "/api/platform/2fa/verification", &psid, &next).await;
    assert_eq!(
        (status, body["stage"].as_str()),
        (200, Some("active")),
        "{body}"
    );
    let active = active.unwrap();
    let (status, _, _) =
        console_call(&ctx, "GET", "/api/platform/tenants", Some(&active), None).await;
    assert_eq!(status, 200);
    console_call(&ctx, "POST", "/api/platform/logout", Some(&active), None).await;
    let (status, _, _) = console_call(&ctx, "GET", "/api/platform/me", Some(&active), None).await;
    assert_eq!(status, 401, "uscito");

    // lo stesso codice non vale una seconda volta; un codice di recupero sì, una volta
    let (psid, _) = login(&ctx, &email).await;
    let (status, _, _) = code(&ctx, "/api/platform/2fa/verification", &psid, &next).await;
    assert_eq!(status, 400, "codice già usato");
    let (status, _, active) = code(
        &ctx,
        "/api/platform/2fa/verification",
        &psid,
        &recovery[0].to_uppercase(),
    )
    .await;
    assert_eq!(status, 200);
    console_call(
        &ctx,
        "POST",
        "/api/platform/logout",
        active.as_deref(),
        None,
    )
    .await;
    let (psid, _) = login(&ctx, &email).await;
    let (status, _, _) = code(&ctx, "/api/platform/2fa/verification", &psid, &recovery[0]).await;
    assert_eq!(status, 400, "codice di recupero già usato");
}

#[laravel::test]
async fn codici_sbagliati_limitati(app: laravel::Application) {
    let ctx = setup(&app).await;
    let email = new_operator(&ctx, PASSWORD).await;
    // accesso e conferma: due tentativi dei dieci dell'email
    operator_session(&ctx, &email, PASSWORD).await;
    let (psid, _) = login(&ctx, &email).await;
    for _ in 0..7 {
        let (status, _, _) = code(&ctx, "/api/platform/2fa/verification", &psid, "000000").await;
        assert_eq!(status, 400);
    }
    let (status, body, _) = code(&ctx, "/api/platform/2fa/verification", &psid, "000000").await;
    assert_eq!(
        (status, body["error"]["code"].as_str()),
        (429, Some("auth.too_many_attempts"))
    );
}

#[laravel::test]
async fn operator_add_tiene_la_verifica_salvo_reset(app: laravel::Application) {
    let ctx = setup(&app).await;
    // SAFETY: stesso valore in ogni test che lo imposta
    unsafe { std::env::set_var("OPERATOR_PASSWORD", PASSWORD) };
    let fresh = format!("op-{}@piattaforma.example", uuid::Uuid::new_v4().simple());
    app.command_args(["operator-add", &fresh, "Nuovo Operatore"])
        .await
        .assert_successful();
    assert_eq!(
        login(&ctx, &fresh).await.1,
        "setup",
        "un operatore nuovo parte senza"
    );

    let email = new_operator(&ctx, PASSWORD).await;
    let (active, _) = operator_session(&ctx, &email, PASSWORD).await;
    app.command_args(["operator-add", &email, "Olga Rinominata"])
        .await
        .assert_successful();
    assert_eq!(
        login(&ctx, &email).await.1,
        "challenge",
        "rilanciato tiene la verifica"
    );
    let (status, _, _) =
        console_call(&ctx, "GET", "/api/platform/tenants", Some(&active), None).await;
    assert_eq!(status, 200);

    app.command_args(["operator-add", &email, "Olga Rinominata", "--reset-2fa"])
        .await
        .assert_successful();
    let (status, _, _) = console_call(&ctx, "GET", "/api/platform/me", Some(&active), None).await;
    assert_eq!(status, 401, "sessioni chiuse");
    let (confirmed, codes): (bool, serde_json::Value) = sqlx::query_as(
        "select totp_confirmed_at is not null, recovery_code_hashes from platform.operator where email = $1",
    )
    .bind(&email)
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    assert_eq!((confirmed, codes), (false, json!([])));
    assert_eq!(login(&ctx, &email).await.1, "setup");
}

#[laravel::test]
async fn con_operator_2fa_false_basta_la_password(app: laravel::Application) {
    let ctx = setup(&app).await;
    let email = new_operator(&ctx, PASSWORD).await;
    // la verifica attivata prima resta salvata: spenta la variabile, non si chiede
    let (psid, stage) = login(&ctx, &email).await;
    assert_eq!(stage, "setup");
    let (_, setup, _) =
        console_call(&ctx, "GET", "/api/platform/2fa/setup", Some(&psid), None).await;
    let secret = setup["secret"].as_str().unwrap().to_owned();
    let (status, _, _) = code(
        &ctx,
        "/api/platform/2fa/confirmation",
        &psid,
        &totp_code(&secret, 0),
    )
    .await;
    assert_eq!(status, 200);

    let on = laravel::resolve::<app::AppState>().await.unwrap();
    app.swap(app::AppState {
        operator_two_factor: false,
        ..app::AppState::clone(&on)
    });
    let (status, body, cookie) = console_call(
        &ctx,
        "POST",
        "/api/platform/login",
        None,
        Some(json!({"email": email, "password": PASSWORD})),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        (body["stage"].as_str(), body["two_factor"].as_bool()),
        (Some("active"), Some(false))
    );
    let psid = cookie.unwrap();
    let (status, _, _) =
        console_call(&ctx, "GET", "/api/platform/tenants", Some(&psid), None).await;
    assert_eq!(status, 200, "la console si apre senza codice");
    assert!(
        crate::console_tenants::actions(&ctx, &email)
            .await
            .contains(&"session.login_without_2fa".to_owned())
    );
    let enabled: bool = sqlx::query_scalar(
        "select totp_secret_enc is not null from platform.operator where email = $1",
    )
    .bind(&email)
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    assert!(enabled, "il segreto resta salvato");

    // riaccesa, torna a chiedere il codice
    app.swap(app::AppState::clone(&on));
    let (_, stage) = login(&ctx, &email).await;
    assert_eq!(stage, "challenge");
}

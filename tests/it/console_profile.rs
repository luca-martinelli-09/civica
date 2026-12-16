//! Console: il profilo dell'operatore (nome, password con quella attuale, nuovi codici di recupero
//! con un codice dell'app) e le sue sessioni, da chiudere una a una o tutte tranne questa.

use crate::common::{Ctx, setup};
use crate::console::{console_call, totp_code};
use crate::console_tenants::{PASSWORD, actions, operator};
use serde_json::{Value, json};

/// Una sessione in più (ferma al codice): il suo cookie.
async fn another_session(ctx: &Ctx, email: &str, password: &str) -> String {
    let (status, body, cookie) = console_call(
        ctx,
        "POST",
        "/api/platform/login",
        None,
        Some(json!({"email": email, "password": password})),
    )
    .await;
    assert_eq!((status, body["stage"].as_str()), (200, Some("challenge")));
    cookie.unwrap()
}

async fn alive(ctx: &Ctx, psid: &str) -> bool {
    console_call(ctx, "GET", "/api/platform/me", Some(psid), None)
        .await
        .0
        == 200
}

#[laravel::test]
async fn profilo_password_codici_e_sessioni(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (email, psid, secret) = operator(&ctx).await;
    let call = |method: &'static str, path: String, body: Option<Value>| {
        let (ctx, psid) = (&ctx, psid.clone());
        async move { console_call(ctx, method, &path, Some(&psid), body).await }
    };

    let second = another_session(&ctx, &email, PASSWORD).await;
    let (status, profile, _) = call("GET", "/api/platform/profile".into(), None).await;
    assert_eq!(status, 200, "{profile}");
    assert_eq!(profile["email"], email.as_str());
    assert_eq!(profile["two_factor"], true);
    assert_eq!(profile["recovery_codes_left"], 10);
    let sessions = profile["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 2);
    let current = sessions.iter().find(|s| s["current"] == true).unwrap();
    let other = sessions.iter().find(|s| s["current"] == false).unwrap();
    assert_eq!(other["stage"], "challenge");

    // questa non si chiude da qui; l'altra sì
    let (status, body, _) = call(
        "DELETE",
        format!(
            "/api/platform/profile/sessions/{}",
            current["id"].as_str().unwrap()
        ),
        None,
    )
    .await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (409, &json!("console.self"))
    );
    let (status, _, _) = call(
        "DELETE",
        format!(
            "/api/platform/profile/sessions/{}",
            other["id"].as_str().unwrap()
        ),
        None,
    )
    .await;
    assert_eq!(status, 204);
    assert!(!alive(&ctx, &second).await);

    // tutte le altre insieme
    let third = another_session(&ctx, &email, PASSWORD).await;
    assert_eq!(
        call("DELETE", "/api/platform/profile/sessions".into(), None)
            .await
            .0,
        204
    );
    assert!(!alive(&ctx, &third).await);
    assert!(alive(&ctx, &psid).await);

    // la password vuole quella attuale; cambiata, chiude le altre sessioni
    let fourth = another_session(&ctx, &email, PASSWORD).await;
    let change =
        |current: &str, new: &str| Some(json!({"current_password": current, "password": new}));
    let (status, body, _) = call(
        "POST",
        "/api/platform/profile/password".into(),
        change("sbagliata-del-tutto", "una-password-nuova-lunga"),
    )
    .await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (400, &json!("console.wrong_password"))
    );
    assert_eq!(
        body["error"]["fields"]["current_password"],
        "console.wrong_password"
    );
    let (status, body, _) = call(
        "POST",
        "/api/platform/profile/password".into(),
        change(PASSWORD, "corta"),
    )
    .await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (400, &json!("auth.password_too_short"))
    );
    let (status, _, _) = call(
        "POST",
        "/api/platform/profile/password".into(),
        change(PASSWORD, "una-password-nuova-lunga"),
    )
    .await;
    assert_eq!(status, 204);
    assert!(!alive(&ctx, &fourth).await);
    assert!(alive(&ctx, &psid).await);
    another_session(&ctx, &email, "una-password-nuova-lunga").await;

    // nuovi codici di recupero solo con un codice dell'app
    let (status, body, _) = call(
        "POST",
        "/api/platform/profile/recovery-codes".into(),
        Some(json!({"code": "000000"})),
    )
    .await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (400, &json!("auth.invalid_code"))
    );
    let (status, body, _) = call(
        "POST",
        "/api/platform/profile/recovery-codes".into(),
        Some(json!({"code": totp_code(&secret, 1)})),
    )
    .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["recovery_codes"].as_array().unwrap().len(), 10);

    // nome ed email
    let (status, _, _) = call(
        "PUT",
        "/api/platform/profile".into(),
        Some(json!({"name": "Olga Profilo", "email": email})),
    )
    .await;
    assert_eq!(status, 204);
    let (_, me, _) = call("GET", "/api/platform/me".into(), None).await;
    assert_eq!(me["name"], "Olga Profilo");

    assert_eq!(
        actions(&ctx, &email).await,
        [
            "session.revoke",
            "session.revoke_others",
            "profile.password",
            "profile.recovery_codes",
            "profile.update"
        ]
    );
}

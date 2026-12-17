//! Isolamento fra enti sull'API. Gli endpoint protetti si ricavano dal contratto OpenAPI
//! (operazioni con `security`): un endpoint nuovo è controllato senza doverlo elencare.

use crate::common::{login, send, setup};
use app::seed;
use axum::http::StatusCode;
use serde_json::Value;

/// (metodo, percorso) delle operazioni che richiedono la sessione; i parametri diventano un UUID.
fn protected() -> Vec<(String, String)> {
    let spec = serde_json::to_value(app::openapi()).unwrap();
    let mut out = vec![];
    for (path, item) in spec["paths"].as_object().unwrap() {
        for (method, op) in item.as_object().unwrap() {
            if op
                .get("security")
                .and_then(Value::as_array)
                .is_some_and(|s| !s.is_empty())
            {
                let path = path
                    .split('/')
                    .map(|seg| {
                        if seg.starts_with('{') {
                            "00000000-0000-7000-8000-000000000000"
                        } else {
                            seg
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("/");
                out.push((method.to_uppercase(), format!("/api{path}")));
            }
        }
    }
    assert!(
        out.len() >= 3,
        "il contratto dovrebbe avere endpoint protetti"
    );
    out
}
#[laravel::test]
async fn login_e_profilo_nel_proprio_ente(app: laravel::Application) {
    let ctx = setup(&app).await;
    let res = login(&ctx.app, &ctx.a, "Anna@Example.org", "password-di-a").await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let cookie = res.session_cookie.expect("cookie di sessione");

    let me = send(&ctx.app, "GET", &ctx.a, "/api/me", Some(&cookie), None).await;
    assert_eq!(me.status, StatusCode::OK);
    assert_eq!(me.body["email"], "anna@example.org");
    assert_eq!(me.body["tenant_slug"], ctx.a.as_str());
}

#[laravel::test]
async fn sessione_di_un_ente_non_vale_su_un_altro(app: laravel::Application) {
    let ctx = setup(&app).await;
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    for (method, path) in protected() {
        let res = send(&ctx.app, &method, &ctx.b, &path, Some(&cookie), None).await;
        assert_eq!(
            res.status,
            StatusCode::UNAUTHORIZED,
            "{method} {path} con la sessione di A su B"
        );
    }
}

#[laravel::test]
async fn endpoint_protetti_rifiutano_senza_sessione(app: laravel::Application) {
    let ctx = setup(&app).await;
    for (method, path) in protected() {
        let res = send(&ctx.app, &method, &ctx.a, &path, None, None).await;
        assert_eq!(
            res.status,
            StatusCode::UNAUTHORIZED,
            "{method} {path} senza sessione"
        );
        assert_eq!(res.body["error"]["code"], "auth.unauthenticated");
    }
}

#[laravel::test]
async fn credenziali_valgono_solo_nel_proprio_ente(app: laravel::Application) {
    let ctx = setup(&app).await;
    let res = login(&ctx.app, &ctx.b, "anna@example.org", "password-di-a").await;
    assert_eq!(res.status, StatusCode::UNAUTHORIZED);
    crate::common::assert_guest(&ctx, &ctx.b, res.session_cookie.as_deref()).await;
}

#[laravel::test]
async fn stessa_email_in_due_enti_sono_due_account(app: laravel::Application) {
    let ctx = setup(&app).await;
    seed::tenant_with_account(&ctx.b, "anna@example.org", "altra-password")
        .await
        .unwrap();

    assert_eq!(
        login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        login(&ctx.app, &ctx.b, "anna@example.org", "altra-password")
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        login(&ctx.app, &ctx.b, "anna@example.org", "password-di-a")
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
}

#[laravel::test]
async fn errori_di_login_indistinguibili(app: laravel::Application) {
    let ctx = setup(&app).await;
    let wrong_password = login(&ctx.app, &ctx.a, "anna@example.org", "sbagliata").await;
    let unknown_email = login(&ctx.app, &ctx.a, "nessuno@example.org", "sbagliata").await;
    assert_eq!(wrong_password.status, StatusCode::UNAUTHORIZED);
    assert_eq!(wrong_password.body, unknown_email.body);
    assert_eq!(
        wrong_password.body["error"]["code"],
        "auth.invalid_credentials"
    );
}

#[laravel::test]
async fn ente_inesistente_o_dominio_senza_ente(app: laravel::Application) {
    let ctx = setup(&app).await;
    for slug in ["ente-che-non-esiste", "localhost"] {
        let host_slug = if slug == "localhost" { "" } else { slug };
        let res = send(&ctx.app, "GET", host_slug, "/api/me", None, None).await;
        assert_eq!(res.status, StatusCode::NOT_FOUND, "host {slug}");
        assert_eq!(res.body["error"]["code"], "tenant.not_found");
    }
}

#[laravel::test]
async fn logout_invalida_la_sessione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    assert_eq!(
        send(
            &ctx.app,
            "POST",
            &ctx.a,
            "/api/auth/logout",
            Some(&cookie),
            None
        )
        .await
        .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        send(&ctx.app, "GET", &ctx.a, "/api/me", Some(&cookie), None)
            .await
            .status,
        StatusCode::UNAUTHORIZED
    );
}

#[laravel::test]
async fn documentazione_e_contratto_senza_ente(app: laravel::Application) {
    let ctx = setup(&app).await;
    // anche su un sottodominio che non è un ente: la documentazione è uguale per tutti
    let spec = send(
        &ctx.app,
        "GET",
        "nessun-ente",
        "/api/openapi.json",
        None,
        None,
    )
    .await;
    assert_eq!(spec.status, StatusCode::OK);
    assert_eq!(spec.body, serde_json::to_value(app::openapi()).unwrap());
    let docs = send(&ctx.app, "GET", "nessun-ente", "/api/docs", None, None).await;
    assert_eq!(docs.status, StatusCode::OK);
}

/// Il contratto salvato per il web è quello del codice, byte per byte.
#[test]
fn contratto_aggiornato() {
    let saved = std::fs::read_to_string("web/src/lib/api/openapi.json").unwrap();
    let current = app::openapi().to_pretty_json().unwrap() + "\n";
    let line = saved
        .lines()
        .zip(current.lines())
        .position(|(a, b)| a != b)
        .map(|i| i + 1);
    assert!(
        saved == current,
        "contratto cambiato (prima riga diversa: {line:?}): \
         ops/cargo.sh run -q -- openapi > web/src/lib/api/openapi.json"
    );
}

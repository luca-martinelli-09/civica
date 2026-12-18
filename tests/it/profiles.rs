//! Profili: ognuno si prova su un ente vuoto senza errori; applicato copia la configurazione e
//! registra la versione; riapplicato non propone differenze.

use crate::common::{Ctx, login, send, setup};
use axum::http::StatusCode;
use serde_json::{Value, json};

async fn call(
    ctx: &Ctx,
    cookie: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, method, &ctx.a, path, Some(cookie), body).await
}

fn changes(report: &Value) -> usize {
    report["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["added"].as_array().unwrap().len() + s["changed"].as_array().unwrap().len())
        .sum()
}

#[laravel::test]
async fn profili_applicati_come_copia(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let list = call(&ctx, &c, "GET", "/api/profiles", None).await;
    let codes: Vec<String> = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["code"].as_str().unwrap().into())
        .collect();
    assert_eq!(codes, ["sport", "banda", "aps", "oratorio"]);

    // senza l'entità `principale` il profilo «aps» non sa dove mettere la tessera
    let dry = call(
        &ctx,
        &c,
        "POST",
        "/api/profiles/aps/application",
        Some(json!({"mode": "dry_run"})),
    )
    .await;
    assert_eq!(dry.status, StatusCode::BAD_REQUEST, "{}", dry.body);
    let entity = call(
        &ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(json!({"code": "principale", "name": "Pro Loco APS",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await;
    assert_eq!(entity.status, StatusCode::CREATED, "{}", entity.body);

    // ogni profilo passa i vincoli del database su un ente vuoto (con la sua entità, come all'attivazione)
    for code in &codes {
        let dry = call(
            &ctx,
            &c,
            "POST",
            &format!("/api/profiles/{code}/application"),
            Some(json!({"mode": "dry_run"})),
        )
        .await;
        assert_eq!(dry.status, StatusCode::OK, "{code}: {}", dry.body);
        assert!(changes(&dry.body) > 0, "{code}");
    }

    let secret = call(&ctx, &c, "POST", "/api/auth/2fa/setup", None)
        .await
        .body["secret"]
        .as_str()
        .unwrap()
        .to_owned();
    let secret = totp_rs::Secret::Encoded(secret).to_bytes().unwrap();
    let totp =
        totp_rs::TOTP::new(totp_rs::Algorithm::SHA1, 6, 1, 30, secret, None, "x".into()).unwrap();
    let enabled = call(
        &ctx,
        &c,
        "POST",
        "/api/auth/2fa/activation",
        Some(json!({"code": totp.generate_current().unwrap()})),
    )
    .await;
    let recovery: Vec<String> =
        serde_json::from_value(enabled.body["recovery_codes"].clone()).unwrap();

    let applied = call(
        &ctx,
        &c,
        "POST",
        "/api/profiles/banda/application",
        Some(json!({"mode": "apply", "code": recovery[0]})),
    )
    .await;
    assert_eq!(applied.status, StatusCode::OK, "{}", applied.body);
    let list = call(&ctx, &c, "GET", "/api/profiles", None).await;
    assert_eq!(list.body[1]["applied_version"], 1);
    let types = call(&ctx, &c, "GET", "/api/offer-types", None).await;
    let lesson = types
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["code"] == "lezione")
        .unwrap()
        .clone();
    assert_eq!(
        lesson["occurrence"]["states"][1]["generates_recovery"],
        true
    );

    // la segreteria gestisce i progetti
    let roles = call(&ctx, &c, "GET", "/api/roles", None).await;
    let segreteria = roles.body["roles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == "segreteria")
        .unwrap();
    assert!(
        segreteria["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p == "project.manage"),
        "{segreteria}"
    );

    // riapplicato: nessuna differenza, e l'ente modifica liberamente la sua copia
    let again = call(
        &ctx,
        &c,
        "POST",
        "/api/profiles/banda/application",
        Some(json!({"mode": "dry_run"})),
    )
    .await;
    assert_eq!(changes(&again.body), 0, "{}", again.body);
}

//! Controlli di coerenza: nascono come avviso, si provano sulle persone, e portati a `block`
//! fermano solo le operazioni elencate in `enforce_on`.

use crate::common::{Ctx, login, send, setup};
use app::checks;
use app::error::AppError;
use app::tenancy::begin;
use axum::http::StatusCode;
use chrono::Duration;
use serde_json::{Value, json};
use uuid::Uuid;

async fn call(
    ctx: &Ctx,
    cookie: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, method, &ctx.a, path, Some(cookie), body).await
}

#[laravel::test]
async fn avviso_poi_blocco_solo_dove_serve(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let cert = call(&ctx, &c, "POST", "/api/document-types", Some(json!({"code": "certificato-medico",
        "name": "Certificato medico", "has_expiry": true, "privacy_class": "special", "reminder_days": [30], "active": true}))).await;
    let cert = cert.body["id"].as_str().unwrap().to_owned();
    let birth = (app::tenancy::today_offline() - Duration::days(365 * 10)).to_string();
    let leo = call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Sole", "birth_date": birth})),
    )
    .await;
    let leo: Uuid = leo.body["id"].as_str().unwrap().parse().unwrap();
    call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ada", "last_name": "Sole", "birth_date": "1980-01-01"})),
    )
    .await;

    let condition = json!({"all": [
        {"field": "person.has_valid_document", "op": "eq", "value": false, "params": {"document_type": "certificato-medico"}},
        {"field": "person.age", "op": "lt", "value": {"param": "eta"}}]});
    let body = |condition: Value, params: Value| {
        json!({"code": "certificato-minori", "name": "Certificato dei minori",
        "condition": condition, "params": params, "enforce_on": ["attendance"],
        "message": "Manca il certificato medico sotto i {{ params.eta }} anni"})
    };

    let bad = call(
        &ctx,
        &c,
        "POST",
        "/api/consistency-checks",
        Some(body(
            json!({"field": "person.shoe_size", "op": "eq", "value": 1}),
            json!({}),
        )),
    )
    .await;
    assert_eq!(bad.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(bad.body["error"]["code"], "field_unknown");
    let missing = call(
        &ctx,
        &c,
        "POST",
        "/api/consistency-checks",
        Some(body(condition.clone(), json!({}))),
    )
    .await;
    assert_eq!(missing.body["error"]["code"], "param_unknown");

    let created = call(
        &ctx,
        &c,
        "POST",
        "/api/consistency-checks",
        Some(body(condition.clone(), json!({"eta": 18}))),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let id = created.body["id"].as_str().unwrap().to_owned();
    let list = call(&ctx, &c, "GET", "/api/consistency-checks", None).await;
    assert_eq!(
        list.body[0]["severity"], "warn",
        "un controllo nuovo nasce come avviso"
    );

    let findings = call(&ctx, &c, "GET", &format!("/api/persons/{leo}/checks"), None).await;
    assert_eq!(
        findings.body[0]["message"], "Manca il certificato medico sotto i 18 anni",
        "{} {}",
        findings.status, findings.body
    );
    let people = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/consistency-checks/{id}/people"),
        None,
    )
    .await;
    let names: Vec<&str> = people
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["first_name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Leo"]);

    let tenant: Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = begin(&ctx.pool, tenant).await.unwrap();
    assert_eq!(
        checks::enforce(&mut tx, "it", leo, "attendance")
            .await
            .unwrap()
            .len(),
        1,
        "avviso, non blocco"
    );
    drop(tx);

    let mut blocking = body(condition, json!({"eta": 18}));
    blocking["severity"] = json!("block");
    let saved = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/consistency-checks/{id}"),
        Some(blocking),
    )
    .await;
    assert_eq!(saved.status, StatusCode::NO_CONTENT, "{}", saved.body);
    let mut tx = begin(&ctx.pool, tenant).await.unwrap();
    let blocked = checks::enforce(&mut tx, "it", leo, "attendance").await;
    assert!(matches!(blocked, Err(AppError::CheckBlocked(ref m)) if m.contains("18 anni")));
    assert!(
        checks::enforce(&mut tx, "it", leo, "enrollment")
            .await
            .unwrap()
            .is_empty(),
        "le iscrizioni non si toccano"
    );
    drop(tx);

    // con il certificato valido il controllo tace
    let expires = (app::tenancy::today_offline() + Duration::days(200)).to_string();
    let doc = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{leo}/documents"),
        Some(json!({"document_type_id": cert, "expires_on": expires})),
    )
    .await;
    assert!(doc.status.is_success(), "{}", doc.body);
    let findings = call(&ctx, &c, "GET", &format!("/api/persons/{leo}/checks"), None).await;
    assert_eq!(findings.body, json!([]));
}

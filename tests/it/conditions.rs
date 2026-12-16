//! Condizioni sulla persona: validazione sul catalogo dell'ente e prova su una persona vera.

use crate::common::{Ctx, login, send, setup};
use chrono::Duration;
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

#[laravel::test]
async fn condizione_provata_su_una_persona(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let cert = call(
        &ctx,
        &c,
        "POST",
        "/api/document-types",
        Some(json!({"code": "certificato-medico", "name": "Certificato",
        "has_expiry": true, "privacy_class": "common", "reminder_days": [30], "active": true})),
    )
    .await
    .body["id"]
        .clone();
    let group = call(
        &ctx,
        &c,
        "POST",
        "/api/custom-field-groups",
        Some(json!({"code": "isee", "name": "ISEE"})),
    )
    .await
    .body["id"]
        .clone();
    call(
        &ctx,
        &c,
        "POST",
        "/api/custom-fields",
        Some(
            json!({"group_id": group, "key": "isee_band", "label": "Fascia ISEE",
        "type": "text", "privacy_class": "common"}),
        ),
    )
    .await;
    let birth = app::tenancy::today_offline() - Duration::days(15 * 366);
    let p = call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Teo", "last_name": "Lago", "birth_date": birth})),
    )
    .await;
    let p = p.body["id"].as_str().unwrap().to_owned();
    call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{p}/documents"),
        Some(json!({"document_type_id": cert,
        "expires_on": app::tenancy::today_offline() + Duration::days(100)})),
    )
    .await;
    call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/persons/{p}/custom"),
        Some(json!({"values": {"isee_band": "B"}})),
    )
    .await;

    let catalog = call(&ctx, &c, "GET", "/api/conditions/person", None).await;
    assert!(
        catalog.body["fields"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["field"] == "custom.isee_band")
    );
    assert!(
        catalog.body["schema"]["$defs"]["predicate"]["properties"]["field"]["enum"]
            .as_array()
            .unwrap()
            .contains(&json!("person.has_valid_document"))
    );

    let check = |cond: Value| {
        call(
            &ctx,
            &c,
            "POST",
            "/api/conditions/person/checks",
            Some(json!({"condition": cond, "person_id": p})),
        )
    };
    let ok = check(json!({"all": [
        {"field": "person.age", "op": "between", "value": [14, 17]},
        {"field": "person.has_valid_document", "op": "eq", "value": true, "params": {"document_type": "certificato-medico"}},
        {"field": "custom.isee_band", "op": "in", "value": ["A", "B"]}
    ]})).await;
    assert_eq!(
        (ok.body["error"].is_null(), ok.body["result"].as_bool()),
        (true, Some(true)),
        "{}",
        ok.body
    );
    assert_eq!(ok.body["facts"]["person.age"], 15);
    let adult = check(json!({"field": "person.age", "op": "gte", "value": 18})).await;
    assert_eq!(adult.body["result"], false);
    let bad = check(json!({"field": "person.reddito", "op": "gt", "value": 1})).await;
    assert_eq!(
        (
            bad.body["error"]["code"].as_str(),
            bad.body["result"].is_null()
        ),
        (Some("field_unknown"), true)
    );
}

//! Tipi di offerta: stati del registro diversi per lezione di musica e allenamento, con i loro
//! effetti; un tipo senza stati propri eredita quelli della piattaforma e lo dice.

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

#[laravel::test]
async fn stati_per_tipo_con_effetti_ed_eredita(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let lesson = call(&ctx, &c, "POST", "/api/offer-types", Some(json!({"code": "lezione", "name": "Lezione di musica",
        "delivery": "individual", "occurrence_states": [
            {"code": "held", "label": "Svolta", "counts_as_held": true, "generates_recovery": false, "counts_as_absence": false},
            {"code": "teacher_absent", "label": "Maestro assente", "counts_as_held": false, "generates_recovery": true, "counts_as_absence": false},
            {"code": "student_absent", "label": "Allievo assente", "counts_as_held": true, "generates_recovery": false, "counts_as_absence": true}]}))).await;
    assert_eq!(lesson.status, StatusCode::CREATED, "{}", lesson.body);
    let training = call(&ctx, &c, "POST", "/api/offer-types", Some(json!({"code": "allenamento", "name": "Allenamento",
        "delivery": "group", "suspension_effect": "reduce", "refund_policy": {"mode": "none"}, "attendance_states": [
            {"code": "present", "label": "Presente", "counts_as_present": true, "counts_as_absence": false},
            {"code": "absent", "label": "Assente", "counts_as_present": false, "counts_as_absence": true},
            {"code": "injured", "label": "Infortunato", "counts_as_present": false, "counts_as_absence": false}]}))).await;
    assert_eq!(training.status, StatusCode::CREATED, "{}", training.body);

    let bad = call(&ctx, &c, "POST", "/api/offer-types", Some(json!({"code": "gita", "name": "Gita", "delivery": "group",
        "attendance_states": [{"code": "x", "label": "X", "counts_as_present": true, "counts_as_absence": true}]}))).await;
    assert_eq!(
        bad.body["error"]["code"], "offer_type.invalid",
        "presenza e assenza insieme"
    );
    let bad_effect = call(
        &ctx,
        &c,
        "POST",
        "/api/offer-types",
        Some(json!({"code": "gita", "name": "Gita",
        "delivery": "group", "suspension_effect": "forget"})),
    )
    .await;
    assert_eq!(bad_effect.body["error"]["code"], "offer_type.invalid");
    let bad_refund = call(
        &ctx,
        &c,
        "POST",
        "/api/offer-types",
        Some(json!({"code": "gita", "name": "Gita",
        "delivery": "group", "refund_policy": {"mode": "sempre"}})),
    )
    .await;
    assert_eq!(bad_refund.body["error"]["code"], "offer_type.invalid");
    let dup = call(
        &ctx,
        &c,
        "POST",
        "/api/offer-types",
        Some(json!({"code": "lezione", "name": "Altra", "delivery": "group"})),
    )
    .await;
    assert_eq!(dup.status, StatusCode::CONFLICT);

    let list = call(&ctx, &c, "GET", "/api/offer-types", None).await;
    let find = |code: &str| {
        list.body
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["code"] == code)
            .unwrap()
            .clone()
    };
    let lesson = find("lezione");
    assert_eq!(lesson["occurrence"]["origin"]["level"], "offer_type");
    assert_eq!(
        lesson["occurrence"]["states"][1]["generates_recovery"],
        true
    );
    assert_eq!(
        lesson["attendance"]["origin"]["level"], "platform",
        "presenze ereditate"
    );
    let training = find("allenamento");
    assert_eq!(training["suspension_effect"], "reduce");
    assert_eq!(training["refund_policy"]["mode"], "none");
    assert!(lesson["suspension_effect"].is_null());
    let injured = &training["attendance"]["states"][2];
    assert_eq!(
        (
            injured["counts_as_present"].as_bool(),
            injured["counts_as_absence"].as_bool()
        ),
        (Some(false), Some(false))
    );
    assert_eq!(training["occurrence"]["origin"]["level"], "platform");

    // tolti gli stati propri, il tipo torna a quelli ereditati
    let id = training["id"].as_str().unwrap();
    let put = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offer-types/{id}"),
        Some(json!({"code": "allenamento", "name": "Allenamento", "delivery": "group"})),
    )
    .await;
    assert_eq!(put.status, StatusCode::NO_CONTENT);
    let list = call(&ctx, &c, "GET", "/api/offer-types", None).await;
    let training = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["code"] == "allenamento")
        .unwrap()
        .clone();
    assert_eq!(training["attendance"]["origin"]["level"], "platform");
    assert_eq!(training["attendance"]["states"][0]["code"], "present");
}

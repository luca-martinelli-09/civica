//! Rapporti con requisiti: un animatore di 15 anni entra solo con l'autorizzazione del tutore.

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

async fn id(res: crate::common::Resp) -> String {
    assert!(res.status.is_success(), "{}", res.body);
    res.body["id"].as_str().unwrap().to_owned()
}

#[laravel::test]
async fn animatore_minorenne_con_autorizzazione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let animatore = id(call(
        &ctx,
        &c,
        "POST",
        "/api/relationship-types",
        Some(json!({"code": "animatore", "name": "Animatore",
                    "min_age": 14, "guardian_consent_under": 18, "active": true})),
    )
    .await)
    .await;
    let ragazzo = id(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Pietro", "last_name": "Sala", "birth_date": "2011-03-10"})),
    )
    .await)
    .await;
    let piccolo = id(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ugo", "last_name": "Sala", "birth_date": "2015-03-10"})),
    )
    .await)
    .await;
    let senza_data = id(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ivo", "last_name": "Sala"})),
    )
    .await)
    .await;
    let mamma = id(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Rita", "last_name": "Sala"})),
    )
    .await)
    .await;
    let open = |person: &str, guardian: Option<&str>| {
        json!({"relationship_type_id": animatore, "person_id": person,
        "valid_from": "2026-11-01", "guardian_consent_person_id": guardian})
    };

    let err = |res: crate::common::Resp| {
        res.body["error"]["code"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };
    assert_eq!(
        err(call(
            &ctx,
            &c,
            "POST",
            "/api/person-relationships",
            Some(open(&piccolo, None))
        )
        .await),
        "relationship.too_young"
    );
    assert_eq!(
        err(call(
            &ctx,
            &c,
            "POST",
            "/api/person-relationships",
            Some(open(&senza_data, None))
        )
        .await),
        "relationship.birth_date_required"
    );
    assert_eq!(
        err(call(
            &ctx,
            &c,
            "POST",
            "/api/person-relationships",
            Some(open(&ragazzo, None))
        )
        .await),
        "relationship.guardian_consent_required"
    );
    // la mamma non è (ancora) tutrice: non può autorizzare
    assert_eq!(
        err(call(
            &ctx,
            &c,
            "POST",
            "/api/person-relationships",
            Some(open(&ragazzo, Some(&mamma)))
        )
        .await),
        "relationship.guardian_consent_required"
    );

    call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mamma, "ward_id": ragazzo, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await;
    let rel = id(call(
        &ctx,
        &c,
        "POST",
        "/api/person-relationships",
        Some(open(&ragazzo, Some(&mamma))),
    )
    .await)
    .await;

    let list = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ragazzo}/relationships"),
        None,
    )
    .await;
    assert_eq!(
        (
            list.body[0]["type_name"].as_str(),
            list.body[0]["guardian_consent_name"].as_str()
        ),
        (Some("Animatore"), Some("Rita Sala"))
    );
    // i campi personalizzati dei rapporti: un gruppo per i rapporti, un sì/no
    let group = id(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-field-groups",
        Some(json!({"code": "rapporto", "name": "Rapporto", "entity": "relationship"})),
    )
    .await)
    .await;
    let field = |key: &str, class: &str| {
        json!({"group_id": group, "key": key, "label": key, "type": "boolean", "required": false,
               "privacy_class": class, "read_roles": [], "active": true})
    };
    assert!(
        !call(
            &ctx,
            &c,
            "POST",
            "/api/custom-fields",
            Some(field("salute_rapporto", "special"))
        )
        .await
        .status
        .is_success(),
        "niente dati particolari sui rapporti"
    );
    id(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-fields",
        Some(field("attivita_occasionale", "common")),
    )
    .await)
    .await;
    let groups = call(
        &ctx,
        &c,
        "GET",
        "/api/custom-fields?entity=relationship",
        None,
    )
    .await;
    assert_eq!(
        groups.body[0]["fields"][0]["key"], "attivita_occasionale",
        "{}",
        groups.body
    );
    let people = call(&ctx, &c, "GET", "/api/custom-fields", None).await;
    assert!(
        !people.body.to_string().contains("attivita_occasionale"),
        "i campi dei rapporti non stanno sulle persone"
    );
    let custom_path = format!("/api/person-relationships/{rel}/custom");
    let set = |v: Value| call(&ctx, &c, "PUT", &custom_path, Some(v));
    assert_eq!(
        set(json!({"attivita_occasionale": "forse"})).await.body["error"]["code"],
        "custom.value_invalid"
    );
    assert_eq!(
        set(json!({"attivita_occasionale": true})).await.status,
        StatusCode::NO_CONTENT
    );
    let list = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ragazzo}/relationships"),
        None,
    )
    .await;
    assert_eq!(list.body[0]["custom"]["attivita_occasionale"], true);
    let csv = call(
        &ctx,
        &c,
        "GET",
        "/api/lists/relationships/file?format=csv",
        None,
    )
    .await;
    let csv = String::from_utf8_lossy(&csv.raw);
    assert!(
        csv.contains("attivita_occasionale") && csv.contains("Sala;Pietro"),
        "{csv}"
    );

    let res = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/person-relationships/{rel}/end"),
        None,
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let timeline = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ragazzo}/timeline"),
        None,
    )
    .await;
    assert!(
        timeline
            .body
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["event_type"] == "relationship.opened")
    );
}

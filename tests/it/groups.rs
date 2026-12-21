//! Gruppi stabili: il passaggio dalla banda giovanile alla banda resta nello storico; le posizioni
//! vengono dall'elenco del gruppo; le condizioni vedono i gruppi di oggi.

use crate::common::{Ctx, login, send, setup};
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

fn ok(r: crate::common::Resp) -> Value {
    assert!(r.status.is_success(), "{} {}", r.status, r.body);
    r.body
}

#[laravel::test]
async fn passaggio_di_gruppo_nello_storico(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let entity = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(json!({"code": "banda", "name": "Banda APS",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await)["id"]
        .clone();
    let unit = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/units",
        Some(json!({"code": "banda", "name": "Banda",
        "legal_entity_id": entity, "active": true})),
    )
    .await)["id"]
        .clone();
    let list = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/option-lists",
        Some(json!({"code": "sezioni", "name": "Sezioni",
        "items": [{"code": "legni", "label": "Legni"}, {"code": "ottoni", "label": "Ottoni"}]})),
    )
    .await)["id"]
        .clone();
    let group = |code: &str, name: &str| json!({"code": code, "name": name, "section_id": unit, "position_list_id": list});
    let junior = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/standing-groups",
        Some(group("banda-giovanile", "Banda giovanile")),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let band = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/standing-groups",
        Some(group("banda", "Banda")),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let leo = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Sole"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let bad = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/standing-groups/{junior}/members"),
        Some(json!({"person_id": leo, "position": "archi"})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "group.position_invalid");
    let membership = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/standing-groups/{junior}/members"),
        Some(json!({"person_id": leo, "position": "legni", "valid_from": "2024-09-01"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let twice = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/standing-groups/{junior}/members"),
        Some(json!({"person_id": leo})),
    )
    .await;
    assert_eq!(twice.body["error"]["code"], "group.already_member");

    // passa alla banda, agli ottoni: il periodo nella giovanile si chiude il giorno prima
    let early = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/standing-group-members/{membership}/change"),
        Some(json!({"standing_group_id": band, "position": "ottoni", "on": "2024-09-01"})),
    )
    .await;
    assert_eq!(early.body["error"]["code"], "structure.dates_invalid");
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/standing-group-members/{membership}/change"),
        Some(json!({"standing_group_id": band, "position": "ottoni", "on": "2026-09-01"})),
    )
    .await);
    let history = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{leo}/standing-groups"),
        None,
    )
    .await);
    let rows: Vec<(&str, &str, Option<&str>)> = history
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["group_name"].as_str().unwrap(),
                m["position_label"].as_str().unwrap(),
                m["valid_to"].as_str(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("Banda", "Ottoni", None),
            ("Banda giovanile", "Legni", Some("2026-08-31"))
        ]
    );
    assert_eq!(
        ok(call(
            &ctx,
            &c,
            "GET",
            &format!("/api/standing-groups/{junior}/members"),
            None
        )
        .await),
        json!([])
    );
    let junior_history = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/standing-groups/{junior}/members?history=true"),
        None,
    )
    .await);
    assert_eq!(junior_history[0]["first_name"], "Leo");

    let check = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/conditions/person/checks",
        Some(json!({"person_id": leo,
        "condition": {"field": "person.standing_groups", "op": "contains", "value": "banda"}})),
    )
    .await);
    assert_eq!(check["result"], true);
    let groups = ok(call(&ctx, &c, "GET", "/api/standing-groups", None).await);
    let count = |code: &str| {
        groups
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["code"] == code)
            .unwrap()["members"]
            .clone()
    };
    assert_eq!(
        (count("banda"), count("banda-giovanile")),
        (json!(1), json!(0))
    );

    // due schede della stessa persona, entrambe nella banda: la fusione chiude il doppione
    let copy = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Sole"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/standing-groups/{band}/members"),
        Some(json!({"person_id": copy})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons/merge",
        Some(json!({"kept_id": leo, "merged_id": copy, "fields": {}})),
    )
    .await);
    let current = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/standing-groups/{band}/members"),
        None,
    )
    .await);
    assert_eq!(
        current.as_array().unwrap().len(),
        1,
        "una sola appartenenza in corso"
    );
    assert_eq!(
        current[0]["position"], "ottoni",
        "resta quella della scheda tenuta"
    );

    // in blocco: due componenti passano ai legni, poi escono; un periodo già chiuso si salta
    let ada = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ada", "last_name": "Sole"})),
    )
    .await)["id"]
        .clone();
    let ada_band = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/standing-groups/{band}/members"),
        Some(json!({"person_id": ada, "position": "ottoni", "valid_from": "2026-09-01"})),
    )
    .await)["id"]
        .clone();
    let leo_band = current[0]["id"].clone();
    let batch = |body: Value| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            call(
                ctx,
                &c,
                "POST",
                "/api/standing-group-members/batch",
                Some(body),
            )
            .await
        }
    };
    let moved = ok(batch(
        json!({"member_ids": [leo_band, ada_band], "action": "change",
        "standing_group_id": band, "position": "legni", "on": "2026-10-01"}),
    )
    .await);
    assert_eq!(moved["done"].as_array().unwrap().len(), 2, "{moved}");
    let now = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/standing-groups/{band}/members"),
        None,
    )
    .await);
    assert!(
        now.as_array()
            .unwrap()
            .iter()
            .all(|m| m["position"] == "legni")
    );
    let ids: Vec<Value> = now
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].clone())
        .collect();
    let mut leaving = ids.clone();
    leaving.push(json!(membership));
    let gone =
        ok(batch(json!({"member_ids": leaving, "action": "leave", "on": "2026-12-31"})).await);
    assert_eq!(gone["done"], json!(ids));
    assert_eq!(
        gone["skipped"],
        json!([{"id": membership, "reason": "not_found"}])
    );
    let unknown = batch(json!({"member_ids": ids, "action": "change", "on": "2026-12-31"})).await;
    assert_eq!(unknown.body["error"]["code"], "enrollment.bulk_invalid");
}

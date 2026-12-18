//! La domanda di ammissione dall'area personale: la mamma la fa per sé e per il figlio, la
//! segreteria la trova fra quelle da decidere col canale `online`.

use crate::common::{login, send, setup};
use crate::offers::{call, ok, person};
use crate::portal::account_for;
use serde_json::json;

#[laravel::test]
async fn domanda_dal_portale_per_se_e_per_il_figlio(app: laravel::Application) {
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
        Some(json!({"code": "pro-loco", "name": "Pro Loco APS",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let socio = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-types",
        Some(json!({"legal_entity_id": entity, "code": "socio", "name": "Socio",
        "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": "board_resolution"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mom = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Marta", "last_name": "Bassi",
        "birth_date": "1984-05-05", "email": "marta.bassi@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kid = person(&ctx, &c, "Teo", "2016-01-01").await;
    let stranger = person(&ctx, &c, "Ugo", "2016-01-01").await;
    ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mom, "ward_id": kid, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    // il modulo dell'ente: il telefono obbligatorio, un campo del socio e il canale fisso
    let group = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-field-groups",
        Some(json!({"code": "domanda", "name": "Domanda", "entity": "membership"})),
    )
    .await)["id"]
        .clone();
    for (key, label) in [("presentato_da", "Presentato da"), ("canale", "Canale")] {
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/custom-fields",
            Some(json!({"group_id": group, "key": key, "label": label,
                "type": "text", "privacy_class": "common"})),
        )
        .await);
    }
    let default = ok(call(
        &ctx,
        &c,
        "GET",
        "/api/tenant/membership-application-flow",
        None,
    )
    .await);
    assert_eq!(default["customized"], false);
    assert!(default["essential"].as_array().unwrap().is_empty());
    let keys: Vec<&str> = default["custom_fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["key"].as_str().unwrap())
        .collect();
    assert!(
        keys.contains(&"presentato_da"),
        "i campi del socio si possono aggiungere"
    );
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/tenant/membership-application-flow",
        Some(
            json!({"flow": {"steps": [{"id": "dati", "title": "Dati", "items": [
                {"type": "field", "field": "first_name", "required": true},
                {"type": "field", "field": "phone", "required": true},
                {"type": "custom", "key": "presentato_da", "required": false},
                {"type": "custom", "key": "canale", "value": "online"}
            ]}]}}),
        ),
    )
    .await);
    let marta = account_for(&ctx, &c, &mom, "marta.bassi@example.org").await;
    let portal = |method: &'static str, body: Option<serde_json::Value>| {
        let (ctx, marta) = (&ctx, marta.clone());
        async move {
            send(
                &ctx.app,
                method,
                &ctx.a,
                "/api/portal/membership-applications",
                Some(&marta),
                body,
            )
            .await
        }
    };
    let apply = |p: &str, category: &str| {
        json!({"person_id": p, "membership_type_id": socio, "category": category, "declaration": true,
            "phone": "333 1234567", "custom": {"presentato_da": "Anna"}})
    };

    let start = portal("GET", None).await.body;
    assert_eq!(start["types"][0]["code"], "socio");
    assert_eq!(
        start["people"].as_array().unwrap().len(),
        2,
        "lei e il figlio"
    );
    assert_eq!(
        start["steps"][0]["items"].as_array().unwrap().len(),
        3,
        "il canale non si vede"
    );
    let me = start["people"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["person_id"] == mom.as_str())
        .unwrap();
    assert_eq!(
        me["values"]["first_name"], "Marta",
        "i dati della scheda già compilati"
    );

    let no_phone = portal(
        "POST",
        Some(json!({"person_id": mom, "membership_type_id": socio, "category": "ordinario"})),
    )
    .await;
    assert_eq!(no_phone.status, 400);
    assert_eq!(
        no_phone.body["error"]["fields"]["phone"],
        "family_signup.required_missing"
    );

    let first = portal("POST", Some(apply(&mom, "ordinario"))).await;
    assert_eq!(first.status, 201, "{:?}", first.body);
    let again = portal("POST", Some(apply(&mom, "ordinario"))).await;
    assert_eq!(again.status, 409);
    assert_eq!(
        again.body["error"]["code"],
        "membership.application_pending"
    );
    let wrong = portal("POST", Some(apply(&kid, "sostenitore"))).await;
    assert_eq!(wrong.status, 400, "categoria che non è del tipo");
    assert_eq!(
        portal("POST", Some(apply(&kid, "ordinario"))).await.status,
        201
    );
    assert_eq!(
        portal("POST", Some(apply(&stranger, "ordinario")))
            .await
            .status,
        404,
        "fuori dalla famiglia"
    );

    let after = portal("GET", None).await.body;
    let pending: usize = after["people"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["pending"].as_array().unwrap().len())
        .sum();
    assert_eq!(pending, 2);

    // la segreteria: due domande online, e una cartacea inserita allo sportello
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-applications",
        Some(json!({"party_id": stranger, "membership_type_id": socio,
            "category": "ordinario", "channel": "paper"})),
    )
    .await);
    let list = ok(call(&ctx, &c, "GET", "/api/membership-applications", None).await);
    let mut channels: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["channel"].as_str().unwrap())
        .collect();
    channels.sort();
    assert_eq!(channels, ["online", "online", "paper"]);

    // approvata, il canale resta nella storia del socio
    let mine = list
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["person_id"] == mom.as_str())
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{mine}/decision"),
        Some(json!({"approve": true, "decided_on": app::tenancy::today_offline(), "decision_ref": "Verbale 1"})),
    )
    .await);
    let member = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/memberships?person_id={mom}"),
        None,
    )
    .await);
    assert_eq!(member[0]["application_channel"], "online");
    let detail = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/memberships/{}", member[0]["id"].as_str().unwrap()),
        None,
    )
    .await);
    assert_eq!(
        detail["custom"]["presentato_da"], "Anna",
        "il campo del socio passa al socio"
    );
    assert_eq!(detail["custom"]["canale"], "online");
    let card = ok(call(&ctx, &c, "GET", &format!("/api/persons/{mom}"), None).await);
    assert_eq!(
        card["phone"], "+393331234567",
        "il telefono del modulo va sulla scheda"
    );
}

//! Rapporti con requisiti: un animatore di 15 anni entra solo con l'autorizzazione dei tutori.

use crate::common::{Ctx, login, send, setup};
use app::sql::Fetch as _;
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
    let papa = id(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Gino", "last_name": "Sala"})),
    )
    .await)
    .await;
    let open = |person: &str, guardians: &[&str]| {
        json!({"relationship_type_id": animatore, "person_id": person,
        "valid_from": "2026-11-01", "guardian_consent_person_ids": guardians})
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
            Some(open(&piccolo, &[]))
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
            Some(open(&senza_data, &[]))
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
            Some(open(&ragazzo, &[]))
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
            Some(open(&ragazzo, &[&mamma]))
        )
        .await),
        "relationship.guardian_consent_required"
    );

    for g in [&mamma, &papa] {
        call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": g, "ward_id": ragazzo, "kind": "parent",
            "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await;
    }
    // un tutore con chi non lo è: rifiutato tutto
    assert_eq!(
        err(call(
            &ctx,
            &c,
            "POST",
            "/api/person-relationships",
            Some(open(&ragazzo, &[&mamma, &piccolo]))
        )
        .await),
        "relationship.guardian_consent_required"
    );
    // entrambi i genitori autorizzano; un doppione nella lista non conta due volte
    let rel = id(call(
        &ctx,
        &c,
        "POST",
        "/api/person-relationships",
        Some(open(&ragazzo, &[&mamma, &papa, &mamma])),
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
    let names = |list: &Value| -> Vec<String> {
        let mut v: Vec<String> = list[0]["guardian_consents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|g| g["name"].as_str().unwrap().to_owned())
            .collect();
        v.sort();
        v
    };
    assert_eq!(list.body[0]["type_name"], "Animatore");
    assert_eq!(
        names(&list.body),
        ["Gino Sala", "Rita Sala"],
        "{}",
        list.body
    );
    assert!(list.body[0]["guardian_consents"][0]["consented_at"].is_string());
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
        &format!("/api/person-relationships/{rel}/ending"),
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

/// Le autorizzazioni dei tutori seguono la fusione dei doppioni e l'anonimizzazione, e quelle
/// scritte fuori dall'API (come la copia della migrazione 0040) si leggono come le altre.
#[laravel::test]
async fn autorizzazioni_dopo_fusione_e_anonimizzazione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let post = |path: &'static str, body: Value| {
        let (ctx, c) = (&ctx, &c);
        async move { id(call(ctx, c, "POST", path, Some(body)).await).await }
    };
    let animatore = post(
        "/api/relationship-types",
        json!({"code": "animatore", "name": "Animatore", "guardian_consent_under": 18, "active": true}),
    )
    .await;
    let volontario = post(
        "/api/relationship-types",
        json!({"code": "volontario", "name": "Volontario", "active": true}),
    )
    .await;
    let person = |first: &str, birth: Option<&str>| json!({"first_name": first, "last_name": "Sala", "birth_date": birth});
    let ragazzo = post("/api/persons", person("Pietro", Some("2011-03-10"))).await;
    let mamma = post("/api/persons", person("Rita", None)).await;
    let papa = post("/api/persons", person("Gino", None)).await;
    let doppione = post("/api/persons", person("Gino", None)).await;
    for g in [&mamma, &papa, &doppione] {
        let res = call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": g, "ward_id": ragazzo, "kind": "parent",
            "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await;
        assert!(res.status.is_success(), "{}", res.body);
    }
    post(
        "/api/person-relationships",
        json!({"relationship_type_id": animatore, "person_id": ragazzo, "valid_from": "2026-11-01",
               "guardian_consent_person_ids": [mamma, papa, doppione]}),
    )
    .await;
    let consents = async || {
        let list = call(
            &ctx,
            &c,
            "GET",
            &format!("/api/persons/{ragazzo}/relationships"),
            None,
        )
        .await;
        let mut all: Vec<(String, String)> = list
            .body
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| {
                r["guardian_consents"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|g| {
                        (
                            r["type_name"].as_str().unwrap().to_owned(),
                            g["name"].as_str().unwrap().to_owned(),
                        )
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        all.sort();
        all
    };

    // il doppione del papà si fonde nel papà: la sua autorizzazione si toglie, non si raddoppia
    let merge = call(
        &ctx,
        &c,
        "POST",
        "/api/persons/merge",
        Some(json!({"kept_id": papa, "merged_id": doppione})),
    )
    .await;
    assert_eq!(merge.status, StatusCode::OK, "{}", merge.body);
    let a = |name: &str| ("Animatore".to_owned(), name.to_owned());
    assert_eq!(consents().await, [a("Gino Sala"), a("Rita Sala")]);

    // la mamma anonimizzata resta come autorizzazione data, col nome anonimo
    let report = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{mamma}/anonymize"),
        Some(json!({"confirm_name": "Rita Sala"})),
    )
    .await;
    assert_eq!(
        report.body["retained"]["person_relationship_guardian_consent"], 1,
        "{}",
        report.body
    );
    let after = consents().await;
    assert_eq!(after[0], a("Gino Sala"));
    assert!(after[1].1.starts_with("Persona anonima "), "{after:?}");

    // una riga copiata dalla migrazione, senza passare dall'API
    let volunteer = post(
        "/api/person-relationships",
        json!({"relationship_type_id": volontario, "person_id": ragazzo, "valid_from": "2026-11-01"}),
    )
    .await;
    let tenant = ctx.tenant(&ctx.a).await;
    app::tenancy::run(tenant, async || {
        app::sql::query(
            "insert into person_relationship_guardian_consent (relationship_id, guardian_id, consented_at)
             values ($1::uuid, $2::uuid, '2026-10-01 08:00')",
        )
        .bind(&volunteer)
        .bind(&papa)
        .exec()
        .await
    })
    .await
    .unwrap();
    assert!(
        consents()
            .await
            .contains(&("Volontario".to_owned(), "Gino Sala".to_owned()))
    );
}

#[laravel::test]
async fn regola_dei_tutori_del_tipo_di_rapporto(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let new_type = |code: &str, rule: &str| {
        json!({"code": code, "name": code, "guardian_consent_under": 18, "active": true,
               "guardian_consent_rule": rule})
    };
    let bad = call(
        &ctx,
        &c,
        "POST",
        "/api/relationship-types",
        Some(new_type("strano", "tutti")),
    )
    .await;
    assert_eq!(
        bad.body["error"]["code"],
        "relationship.guardian_rule_invalid"
    );
    let both = id(call(
        &ctx,
        &c,
        "POST",
        "/api/relationship-types",
        Some(new_type("entrambi", "both")),
    )
    .await)
    .await;
    let declared = id(call(
        &ctx,
        &c,
        "POST",
        "/api/relationship-types",
        Some(new_type("dichiarazione", "one_with_declaration")),
    )
    .await)
    .await;
    // senza regola: basta un tutore
    let plain = id(call(
        &ctx,
        &c,
        "POST",
        "/api/relationship-types",
        Some(json!({"code": "uno", "name": "Uno", "guardian_consent_under": 18, "active": true})),
    )
    .await)
    .await;
    let types = call(&ctx, &c, "GET", "/api/relationship-types", None).await;
    let rule_of = |id: &str| {
        types
            .body
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["id"] == id)
            .unwrap()["guardian_consent_rule"]
            .clone()
    };
    assert_eq!(rule_of(&plain), "one");
    assert_eq!(rule_of(&both), "both");

    let person = |first: &'static str, birth: Option<&'static str>| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            id(call(
                ctx,
                &c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first, "last_name": "Neri", "birth_date": birth})),
            )
            .await)
            .await
        }
    };
    let kid = person("Ivo", Some("2012-05-01")).await;
    let mom = person("Sara", None).await;
    let dad = person("Remo", None).await;
    for g in [&mom, &dad] {
        call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": g, "ward_id": kid, "kind": "parent",
            "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await;
    }
    let open = |kind: &str, guardians: &[&str], declaration: bool| {
        json!({"relationship_type_id": kind, "person_id": kid, "valid_from": "2026-11-01",
               "guardian_consent_person_ids": guardians, "guardian_declaration": declaration})
    };
    let code = |res: crate::common::Resp| res.body["error"]["code"].clone();

    // «servono entrambi»: un genitore solo è rifiutato, anche con la dichiarazione
    for declaration in [false, true] {
        let res = call(
            &ctx,
            &c,
            "POST",
            "/api/person-relationships",
            Some(open(&both, &[&mom], declaration)),
        )
        .await;
        assert_eq!(code(res), "relationship.guardians_missing");
    }
    id(call(
        &ctx,
        &c,
        "POST",
        "/api/person-relationships",
        Some(open(&both, &[&mom, &dad], false)),
    )
    .await)
    .await;

    // «uno con dichiarazione»: un genitore solo serve con la dichiarazione
    let res = call(
        &ctx,
        &c,
        "POST",
        "/api/person-relationships",
        Some(open(&declared, &[&dad], false)),
    )
    .await;
    assert_eq!(code(res), "relationship.guardians_missing");
    id(call(
        &ctx,
        &c,
        "POST",
        "/api/person-relationships",
        Some(open(&declared, &[&dad], true)),
    )
    .await)
    .await;

    // «basta un tutore»
    id(call(
        &ctx,
        &c,
        "POST",
        "/api/person-relationships",
        Some(open(&plain, &[&mom], false)),
    )
    .await)
    .await;

    let list = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{kid}/relationships"),
        None,
    )
    .await;
    let row = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["type_name"] == "dichiarazione")
        .unwrap()
        .clone();
    assert_eq!(row["guardian_consents"][0]["declaration"], true, "{row}");
}

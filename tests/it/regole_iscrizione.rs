//! Regole d'iscrizione: chi può iscriversi (solo soci, solo chi è già iscritto a un'altra
//! attività), le regole comuni delle opzioni (lo stesso laboratorio una volta sola, settimane
//! consecutive) e le regole scritte, provate sulle iscrizioni passate prima di salvarle.

use crate::common::{Ctx, login, setup};
use crate::offerte::{call, ok, person, structure};
use serde_json::{Value, json};

/// Nuova offerta del tipo grest pubblicata, con le opzioni date.
async fn offer(
    ctx: &Ctx,
    c: &str,
    (unit, kind): &(String, String),
    code: &str,
    options: Value,
) -> (String, Value) {
    let id = ok(call(
        ctx,
        c,
        "POST",
        "/api/offers",
        Some(json!({"code": code, "name": code,
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        ctx,
        c,
        "PUT",
        &format!("/api/offers/{id}/options"),
        Some(json!({"options": options})),
    )
    .await);
    let detail = ok(call(ctx, c, "GET", &format!("/api/offers/{id}"), None).await);
    (id, detail)
}

fn choice(detail: &Value, code: &str) -> String {
    detail["options"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|o| o["choices"].as_array().unwrap().clone())
        .find(|ch| ch["code"] == code)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[laravel::test]
async fn solo_chi_e_gia_iscritto_al_corso_base(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let catalog = ok(call(&ctx, &c, "GET", "/api/conditions/person", None).await);
    let fields: Vec<&str> = catalog["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|f| f["field"].as_str())
        .collect();
    assert!(
        fields.contains(&"person.enrolled_offers")
            && fields.contains(&"person.enrolled_offer_types"),
        "{fields:?}"
    );

    let s = structure(&ctx, &c).await;
    let (base, _) = offer(&ctx, &c, &s, "corso-base", json!([])).await;
    let (advanced, _) = offer(&ctx, &c, &s, "corso-avanzato", json!([])).await;
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{advanced}/requirements"), Some(json!({"requirements": [
        {"code": "base", "name": "Serve il corso base", "severity": "block",
         "condition": {"field": "person.enrolled_offers", "op": "contains", "value": "corso-base"}}]}))).await);
    let ada = person(&ctx, &c, "Ada", "2012-03-01").await;
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{advanced}/enrollments"),
        Some(json!({"person_id": ada})),
    )
    .await;
    assert_eq!(
        (
            r.body["error"]["code"].as_str(),
            r.body["error"]["detail"].as_str()
        ),
        (
            Some("enrollment.requirement_failed"),
            Some("Serve il corso base")
        )
    );
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{base}/enrollments"),
        Some(json!({"person_id": ada})),
    )
    .await);
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{advanced}/enrollments"),
        Some(json!({"person_id": ada})),
    )
    .await;
    assert_eq!(r.status, 201, "{}", r.body);
}

#[laravel::test]
async fn grest_stesso_laboratorio_una_volta_e_danza_di_fila(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let s = structure(&ctx, &c).await;
    let labs: Vec<Value> = (1..=3)
        .flat_map(|w| {
            [json!({"code": format!("s{w}-cucina"), "label": "Cucina", "parent": format!("s{w}")}),
             json!({"code": format!("s{w}-danza"), "label": "Danza", "parent": format!("s{w}"), "min_consecutive": 2, "capacity": 10})]
        })
        .collect();
    let (id, detail) = offer(&ctx, &c, &s, "grest-estate", json!([
        {"code": "settimana", "label": "Settimana", "min_choices": 1, "max_choices": 3, "choices": [
            {"code": "s1", "label": "Prima"}, {"code": "s2", "label": "Seconda"}, {"code": "s3", "label": "Terza"}]},
        {"code": "laboratorio", "label": "Laboratorio", "min_choices": 1, "max_choices": 1,
         "per_choice_of": "settimana", "no_repeat": true, "choices": labs}])).await;
    assert_eq!(detail["options"][1]["no_repeat"], true);
    assert_eq!(detail["options"][1]["choices"][1]["min_consecutive"], 2);
    let yaml =
        String::from_utf8(call(&ctx, &c, "GET", "/api/config/export", None).await.raw).unwrap();
    assert!(
        yaml.contains("no_repeat: true") && yaml.contains("min_consecutive: 2"),
        "le regole viaggiano con l'offerta"
    );

    let ch = |codes: &[&str]| {
        codes
            .iter()
            .map(|code| choice(&detail, code))
            .collect::<Vec<_>>()
    };
    let path = format!("/api/offers/{id}/enrollments");
    let kid = person(&ctx, &c, "Bea", "2016-01-01").await;
    for (codes, why) in [
        (
            vec!["s1", "s2", "s1-cucina", "s2-cucina"],
            "Laboratorio: Cucina una volta sola",
        ),
        (
            vec!["s1", "s3", "s1-danza", "s3-danza"],
            "Danza: almeno 2 di fila (Settimana)",
        ),
    ] {
        let r = call(
            &ctx,
            &c,
            "POST",
            &path,
            Some(json!({"person_id": kid, "choices": ch(&codes)})),
        )
        .await;
        assert_eq!(r.body["error"]["detail"], why, "{}", r.body);
    }
    ok(call(&ctx, &c, "POST", &path,
        Some(json!({"person_id": kid, "choices": ch(&["s1", "s2", "s3", "s1-cucina", "s2-danza", "s3-danza"])}))).await);
}

#[laravel::test]
async fn regola_scritta_provata_prima_di_salvarla(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let s = structure(&ctx, &c).await;
    let labs: Vec<Value> = (1..=3)
        .flat_map(|w| {
            [json!({"code": format!("s{w}-cucina"), "label": "Cucina", "parent": format!("s{w}")}),
             json!({"code": format!("s{w}-danza"), "label": "Danza", "parent": format!("s{w}")})]
        })
        .collect();
    let (id, detail) = offer(&ctx, &c, &s, "grest-script", json!([
        {"code": "settimana", "label": "Settimana", "min_choices": 1, "max_choices": 3, "choices": [
            {"code": "s1", "label": "Prima"}, {"code": "s2", "label": "Seconda"}, {"code": "s3", "label": "Terza"}]},
        {"code": "laboratorio", "label": "Laboratorio", "min_choices": 1, "max_choices": 1,
         "per_choice_of": "settimana", "choices": labs}])).await;
    let ch = |codes: &[&str]| {
        codes
            .iter()
            .map(|code| choice(&detail, code))
            .collect::<Vec<_>>()
    };
    let path = format!("/api/offers/{id}/enrollments");
    let ada = person(&ctx, &c, "Ada", "2015-01-01").await;
    let bea = person(&ctx, &c, "Bea", "2015-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(json!({"person_id": ada, "choices": ch(&["s1", "s2", "s1-danza", "s2-danza"])})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(json!({"person_id": bea, "choices": ch(&["s1", "s3", "s1-danza", "s3-cucina"])})),
    )
    .await);

    let rule = r#"count("laboratorio", "Danza") == 0 or consecutive("laboratorio", "Danza") >= 2"#;
    let bad = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{id}/rule-preview"),
        Some(json!({"script": "person.colore > 1"})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "offer.invalid", "{}", bad.body);
    let preview = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{id}/rule-preview"),
        Some(json!({"script": rule})),
    )
    .await);
    let holds = |name: &str| {
        preview
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["person_name"] == name)
            .unwrap()["holds"]
            .clone()
    };
    assert_eq!(
        (holds("Ada Grest"), holds("Bea Grest")),
        (json!(true), json!(false)),
        "{preview}"
    );

    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{id}/requirements"), Some(json!({"requirements": [
        {"code": "danza", "name": "Danza: almeno due settimane di fila", "severity": "block", "script": rule}]}))).await);
    let reqs =
        ok(call(&ctx, &c, "GET", &format!("/api/offers/{id}"), None).await)["requirements"].clone();
    assert_eq!(reqs[0]["script"], rule);
    let yaml =
        String::from_utf8(call(&ctx, &c, "GET", "/api/config/export", None).await.raw).unwrap();
    assert!(
        yaml.contains("consecutive("),
        "la regola viaggia con l'offerta"
    );
    let cia = person(&ctx, &c, "Cia", "2015-01-01").await;
    let r = call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(json!({"person_id": cia, "choices": ch(&["s2", "s2-danza"])})),
    )
    .await;
    assert_eq!(
        (
            r.body["error"]["code"].as_str(),
            r.body["error"]["detail"].as_str()
        ),
        (
            Some("enrollment.requirement_failed"),
            Some("Danza: almeno due settimane di fila")
        )
    );
    ok(call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(json!({"person_id": cia, "choices": ch(&["s2", "s3", "s2-danza", "s3-danza"])})),
    )
    .await);
}

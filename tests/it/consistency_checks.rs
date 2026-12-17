//! Controlli di coerenza: nascono come avviso, si provano sulle persone, e portati a `block`
//! fermano solo le operazioni elencate in `enforce_on`.

use crate::common::{Ctx, login, send, setup};
use crate::offers::{ok, person, structure};
use app::actions::checks;
use app::error::AppError;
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

    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    let warned = app::tenancy::run(tenant, async || checks::enforce(leo, "attendance").await)
        .await
        .unwrap();
    assert_eq!(warned.len(), 1, "avviso, non blocco");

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
    let blocked =
        app::tenancy::run(tenant, async || checks::enforce(leo, "attendance").await).await;
    assert!(matches!(blocked, Err(AppError::CheckBlocked(ref m)) if m.contains("18 anni")));
    let enrollment = app::tenancy::run(tenant, async || checks::enforce(leo, "enrollment").await)
        .await
        .unwrap();
    assert!(enrollment.is_empty(), "le iscrizioni non si toccano");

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

/// Ogni operazione di `enforce_on` si ferma davvero, e solo lei; «Approvazione» mette in attesa.
#[laravel::test]
async fn ogni_operazione_ha_il_suo_controllo(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let post = |path: String, body: Value| {
        let (ctx, c) = (&ctx, &c);
        async move { call(ctx, c, "POST", &path, Some(body)).await }
    };
    let (unit, kind) = structure(&ctx, &c).await;
    let entity =
        ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"][0]["id"].clone();
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    let bea = person(&ctx, &c, "Bea", "1990-01-01").await;

    // una lezione di ieri con Ada iscritta, un campo da prenotare, un addebito e un modello
    let yesterday = app::tenancy::today_offline() - Duration::days(1);
    let offer = async |code: &str| {
        ok(post(
            "/api/offers".into(),
            json!({"code": code, "name": code, "offer_type_id": kind, "section_id": unit,
                "status": "published", "starts_on": yesterday, "ends_on": yesterday}),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (course, other) = (offer("corso").await, offer("altro").await);
    ok(post(
        format!("/api/offers/{course}/enrollments"),
        json!({"person_id": ada}),
    )
    .await);
    ok(post(
        format!("/api/offers/{course}/schedules"),
        json!({"dtstart": format!("{yesterday}T10:00:00"), "duration_minutes": 60, "rrule": "FREQ=DAILY;COUNT=1"}),
    )
    .await);
    ok(post(
        format!("/api/offers/{course}/occurrences/generation"),
        json!({}),
    )
    .await);
    let lessons = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/occurrences?from={yesterday}T00:00:00Z&to={yesterday}T23:59:59Z"),
        None,
    )
    .await);
    let lesson = lessons[0]["id"].as_str().unwrap().to_owned();
    let space = ok(post(
        "/api/spaces".into(),
        json!({"section_id": unit, "code": "campo", "name": "Campo"}),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let every_day: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["08:00", "22:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let saved = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/spaces/{space}/booking-settings"),
        Some(
            json!({"status": "published", "party_min": 1, "party_max": 4, "opening_hours": every_day,
            "booking_rules": {"slot_minutes": 60, "hold_minutes": 10}, "rates": []}),
        ),
    )
    .await;
    assert_eq!(saved.status, StatusCode::NO_CONTENT, "{}", saved.body);
    let tomorrow = app::tenancy::today_offline() + Duration::days(1);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{space}/slots?day={tomorrow}"),
        None,
    )
    .await);
    ok(post(
        format!("/api/persons/{ada}/charges"),
        json!({"legal_entity_id": entity, "description": "Maglietta", "amount_cents": 2000,
            "revenue_category": null, "revenue_nature": "specific_consideration", "due_on": yesterday}),
    )
    .await);
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ada}/charges"),
        None,
    )
    .await);
    let installment = charges
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["description"] == "Maglietta")
        .unwrap()["installments"][0]["id"]
        .clone();
    let pay = json!({"payer_person_id": ada, "payer_organization_id": null, "method": "cash",
        "amount_cents": 500, "received_on": yesterday, "note": null,
        "installment_ids": [installment], "issue_receipt": false});
    let payment = ok(post("/api/payments".into(), pay.clone()).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(post(
        "/api/document-templates/lettera/versions".into(),
        json!({"kind": "letter", "name": "Lettera", "paper": "a4", "html": "<p>Ciao</p>"}),
    )
    .await);

    let check = |operation: &str, severity: &str| {
        json!({"code": "prova", "name": "Prova", "params": {}, "message": "Motivo del blocco",
            "condition": {"field": "person.age", "op": "gt", "value": 1},
            "severity": severity, "enforce_on": [operation]})
    };
    let id = ok(post(
        "/api/consistency-checks".into(),
        check("enrollment", "block"),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let set = async |operation: &str, severity: &str| {
        let saved = call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/consistency-checks/{id}"),
            Some(check(operation, severity)),
        )
        .await;
        assert_eq!(saved.status, StatusCode::NO_CONTENT, "{}", saved.body);
    };
    let record = async |status: &str| {
        call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/occurrences/{lesson}/record"),
            Some(json!({"state": "held", "attendances": [{"person_id": ada, "status": status}]})),
        )
        .await
    };
    let book = json!({"space_id": space, "person_id": ada, "starts_at": slots[0]["starts_at"], "party_size": 1});
    let enroll = format!("/api/offers/{other}/enrollments");
    let refund = json!({"amount_cents": 1, "method": "cash", "reason": "Prova"});
    let blocked = |r: crate::common::Resp, what: &str| {
        assert_eq!(r.status, StatusCode::CONFLICT, "{what}: {}", r.body);
        assert_eq!(r.body["error"]["code"], "check.blocked", "{what}");
        assert_eq!(
            r.body["error"]["detail"], "Ada Grest: Motivo del blocco",
            "{what}"
        );
    };

    blocked(
        post(enroll.clone(), json!({"person_id": ada})).await,
        "enrollment",
    );
    set("attendance", "block").await;
    blocked(record("present").await, "attendance");
    let absent = record("absent").await;
    assert_eq!(
        absent.status,
        StatusCode::NO_CONTENT,
        "l'assenza si segna: {}",
        absent.body
    );
    set("register", "block").await;
    blocked(record("present").await, "register");
    let same = record("absent").await;
    assert_eq!(
        same.status,
        StatusCode::NO_CONTENT,
        "chi non cambia non ferma il registro"
    );
    set("booking", "block").await;
    blocked(post("/api/bookings".into(), book.clone()).await, "booking");
    set("payment", "block").await;
    blocked(post("/api/payments".into(), pay.clone()).await, "payment");
    set("refund", "block").await;
    blocked(
        post(format!("/api/payments/{payment}/refund"), refund).await,
        "refund",
    );
    ok(post("/api/payments".into(), pay).await);
    set("document", "block").await;
    blocked(
        post(
            format!("/api/persons/{ada}/issued-documents"),
            json!({"code": "lettera"}),
        )
        .await,
        "document",
    );
    ok(post("/api/bookings".into(), book).await);

    set("enrollment", "approval").await;
    let waiting = ok(post(enroll.clone(), json!({"person_id": ada})).await);
    assert_eq!(waiting["status"], "pending_approval");
    set("enrollment", "warn").await;
    let warned = ok(post(enroll, json!({"person_id": bea})).await);
    assert_eq!(warned["status"], "active");
    assert_eq!(warned["warnings"], json!(["Motivo del blocco"]));
}

//! Date correggibili: il giorno dell'iscrizione (anche all'iscrizione, con le rate che lo
//! seguono), la scadenza di una rata, l'inizio di una tutela e di un'assegnazione, la quota
//! compresa nel corso e lo storico degli stati del socio.

use crate::common::{login, setup};
use crate::offers::{call, ok, person, structure};
use app::models::Message;
use app::tenancy;
use serde_json::{Value, json};

#[laravel::test]
async fn date_registrate_dopo(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    ok(call(&ctx, &c, "PUT", "/api/installment-plans", Some(json!({"code": "tre-rate", "name": "Tre rate",
        "lines": [{"share_bp": 10000, "due_rule": {"kind": "monthly", "day_of_month": 5, "count": 3}}]}))).await);
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "flauto", "name": "Flauto",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await));
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/prices"), Some(json!([
        {"code": "corso", "label": "Corso", "amount_cents": 30000, "revenue_nature": "specific_consideration",
         "installment_plan": "tre-rate"}]))).await);
    let (ada, mamma, bea) = (
        person(&ctx, &c, "Ada", "2015-04-01").await,
        person(&ctx, &c, "Paola", "1985-02-01").await,
        person(&ctx, &c, "Bea", "1990-01-01").await,
    );
    let enroll = |body: Value| {
        let (ctx, c) = (&ctx, c.clone());
        let path = format!("/api/offers/{offer}/enrollments");
        async move { call(ctx, &c, "POST", &path, Some(body)).await }
    };

    // il giorno dell'iscrizione: non nel futuro
    let res = enroll(json!({"person_id": ada, "enrolled_on": "2099-01-01"})).await;
    assert_eq!(res.body["error"]["code"], "offer.invalid", "{}", res.body);
    let enrollment = id(ok(enroll(
        json!({"person_id": ada, "enrolled_on": "2025-09-20"}),
    )
    .await));
    let detail = |e: String| {
        let (ctx, c) = (&ctx, c.clone());
        async move { ok(call(ctx, &c, "GET", &format!("/api/enrollments/{e}"), None).await) }
    };
    // arrivata online altrove e registrata dopo: resta online
    let ivo = person(&ctx, &c, "Ivo", "2014-01-01").await;
    let online = id(ok(enroll(
        json!({"person_id": ivo, "enrolled_on": "2025-09-21", "channel": "online", "notify": false}),
    )
    .await));
    assert_eq!(detail(online).await["enrollment"]["channel"], "online");
    let row = detail(enrollment.clone()).await;
    // la mezzanotte italiana del 20 settembre (ora legale)
    assert_eq!(
        row["enrollment"]["created_at"], "2025-09-19T22:00:00Z",
        "{row}"
    );
    assert_eq!(row["facts"]["activated_at"], "2025-09-19T22:00:00Z");
    let charges = |p: String| {
        let (ctx, c) = (&ctx, c.clone());
        async move { ok(call(ctx, &c, "GET", &format!("/api/persons/{p}/charges"), None).await) }
    };
    let rates = charges(ada.clone()).await[0]["installments"].clone();
    let dues: Vec<&str> = rates
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["due_date"].as_str().unwrap())
        .collect();
    assert_eq!(dues, ["2025-10-05", "2025-11-05", "2025-12-05"], "{rates}");

    // senza riepilogo a chi paga: un'iscrizione già pagata registrata dopo
    let paid_before = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Teo",
        "last_name": "Neri", "birth_date": "1990-01-01", "email": "teo.neri@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(
        enroll(json!({"person_id": paid_before, "enrolled_on": "2025-09-20", "notify": false}))
            .await,
    );
    let tenant = ctx.tenant(&ctx.a).await;
    let summaries = tenancy::run(tenant, async || {
        Message::query()
            .filter(Message::template.eq("enrollment-summary"))
            .count()
            .await
    })
    .await
    .unwrap();
    assert_eq!(summaries, 0);

    // il giorno si corregge dopo
    let date = format!("/api/enrollments/{enrollment}/date");
    let future = call(
        &ctx,
        &c,
        "PUT",
        &date,
        Some(json!({"enrolled_on": "2099-01-01"})),
    )
    .await;
    assert_eq!(future.body["error"]["code"], "offer.invalid");
    let res = call(
        &ctx,
        &c,
        "PUT",
        &date,
        Some(json!({"enrolled_on": "2025-01-15"})),
    )
    .await;
    assert_eq!(res.status, 204, "{}", res.body);
    let row = detail(enrollment.clone()).await;
    assert_eq!(row["enrollment"]["created_at"], "2025-01-14T23:00:00Z");
    assert_eq!(row["facts"]["activated_at"], "2025-01-14T23:00:00Z");

    // la scadenza di una rata
    let rate = rates[1]["id"].as_str().unwrap().to_owned();
    let res = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/installments/{rate}/due-date"),
        Some(json!({"due_date": "2025-11-30"})),
    )
    .await;
    assert_eq!(res.status, 204, "{}", res.body);
    assert_eq!(
        charges(ada.clone()).await[0]["installments"][1]["due_date"],
        "2025-11-30"
    );
    let missing = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/installments/{offer}/due-date"),
        Some(json!({"due_date": "2025-11-30"})),
    )
    .await;
    assert_eq!(missing.status, 404);

    // le rate unite nella prima: dovuto e incassi passano alla prima, con la sua scadenza
    for (i, cents) in [(1, 6000), (2, 4000)] {
        let r = call(
            &ctx,
            &c,
            "POST",
            "/api/payments",
            Some(json!({"payer_person_id": ada, "method": "cash",
            "amount_cents": cents, "received_on": "2025-11-01", "installment_ids": [rates[i]["id"]],
            "issue_receipt": false})),
        )
        .await;
        assert_eq!(r.status, 201, "{}", r.body);
    }
    let charge = charges(ada.clone()).await[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let merge = format!("/api/charges/{charge}/installment-merge");
    let res = call(&ctx, &c, "POST", &merge, None).await;
    assert_eq!(res.status, 204, "{}", res.body);
    let after = charges(ada.clone()).await[0].clone();
    let live: Vec<&Value> = after["installments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["cancelled"] == false)
        .collect();
    assert_eq!(live.len(), 1, "{after}");
    assert_eq!(live[0]["amount_cents"], 30000, "{after}");
    assert_eq!(live[0]["due_date"], "2025-10-05", "{after}");
    assert_eq!(live[0]["paid_cents"], 10000, "{after}");
    let again = call(&ctx, &c, "POST", &merge, None).await;
    assert_eq!(
        again.body["error"]["code"], "payment.invalid",
        "una rata sola"
    );

    // il riepilogo dell'iscrizione in PDF, generato a mano: voci, scadenze e pagato di adesso
    let doc = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/enrollments/{enrollment}/summary-document"),
        None,
    )
    .await;
    assert_eq!(doc.status, 201, "{}", doc.body);
    let page = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/issued-documents/{}/preview", id(doc.body)),
        None,
    )
    .await;
    let page = String::from_utf8_lossy(&page.raw);
    assert!(page.contains("Riepilogo dell"), "{page}");
    assert!(
        page.contains("Flauto")
            && page.contains("300,00")
            && page.contains("100,00")
            && page.contains("200,00"),
        "{page}"
    );

    // l'inizio di una tutela, alla nascita e corretto dopo
    let rights = json!({"kind": "parent", "can_view": true, "can_enroll": true, "can_pay": true,
        "receives_communications": true, "can_sign": true});
    let mut link = rights.clone();
    link["guardian_id"] = mamma.clone().into();
    link["ward_id"] = ada.clone().into();
    link["valid_from"] = "2099-01-01".into();
    let future = call(&ctx, &c, "POST", "/api/guardianships", Some(link.clone())).await;
    assert_eq!(future.status, 400, "{}", future.body);
    link["valid_from"] = "2015-04-01".into();
    let tutela = id(ok(
        call(&ctx, &c, "POST", "/api/guardianships", Some(link)).await
    ));
    let family = |p: String| {
        let (ctx, c) = (&ctx, c.clone());
        async move { ok(call(ctx, &c, "GET", &format!("/api/persons/{p}/family"), None).await) }
    };
    assert_eq!(
        family(ada.clone()).await["guardians"][0]["valid_from"],
        "2015-04-01"
    );
    let mut changed = rights.clone();
    changed["valid_from"] = "2016-01-01".into();
    let res = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/guardianships/{tutela}"),
        Some(changed),
    )
    .await;
    assert_eq!(res.status, 204, "{}", res.body);
    let res = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/guardianships/{tutela}"),
        Some(rights),
    )
    .await;
    assert_eq!(res.status, 204, "senza giorno resta com'è");
    assert_eq!(
        family(ada.clone()).await["guardians"][0]["valid_from"],
        "2016-01-01"
    );

    // l'insegnante assegnato da un giorno passato
    let teacher = person(&ctx, &c, "Marta", "1980-01-01").await;
    let assignments = format!("/api/enrollments/{enrollment}/assignments");
    ok(call(
        &ctx,
        &c,
        "POST",
        &assignments,
        Some(json!({"staff_person_id": teacher, "valid_from": "2025-09-22"})),
    )
    .await);
    assert_eq!(
        ok(call(&ctx, &c, "GET", &assignments, None).await)[0]["valid_from"],
        "2025-09-22"
    );

    // il socio: quota compresa nel corso e storico degli stati
    let entity = ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let socio = id(ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "rollover_day": "10-01",
        "categories": [{"code": "allievo", "name": "Allievo"}], "admission_mode": "board_resolution"}))).await));
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/legal-entities/{entity}/membership-status-rules"),
        Some(json!({"rules": crate::members::rules(3), "preview": false})),
    )
    .await);
    let member = id(ok(call(&ctx, &c, "POST", "/api/memberships", Some(json!({"legal_entity_id": entity,
        "party_id": ada, "membership_type_id": socio, "category": "allievo", "admitted_on": "2025-09-20",
        "admission_ref": "Delibera 3/2025"}))).await));
    let period = id(ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/memberships/{member}/periods"),
        Some(json!({"paid_on": "2025-09-20"})),
    )
    .await));
    let period_path = format!("/api/memberships/{member}/periods/{period}");
    let bea_enrollment = id(ok(enroll(json!({"person_id": bea})).await));
    let foreign = call(
        &ctx,
        &c,
        "PUT",
        &period_path,
        Some(json!({"starts_on": "2025-01-01",
        "ends_on": "2025-12-31", "enrollment_id": bea_enrollment})),
    )
    .await;
    assert_eq!(
        foreign.body["error"]["code"], "membership.invalid",
        "l'iscrizione di un'altra"
    );
    ok(call(
        &ctx,
        &c,
        "PUT",
        &period_path,
        Some(json!({"starts_on": "2025-01-01",
        "ends_on": "2025-12-31", "enrollment_id": enrollment})),
    )
    .await);
    let show = |m: String| {
        let (ctx, c) = (&ctx, c.clone());
        async move { ok(call(ctx, &c, "GET", &format!("/api/memberships/{m}"), None).await) }
    };
    let shown = show(member.clone()).await;
    assert_eq!(
        shown["periods"][0]["enrollment_id"],
        enrollment.as_str(),
        "{shown}"
    );
    assert_eq!(shown["periods"][0]["enrollment_offer_name"], "Flauto");
    assert_eq!(shown["periods"][0]["fee_status"], "paid");
    ok(call(
        &ctx,
        &c,
        "PUT",
        &period_path,
        Some(json!({"starts_on": "2025-01-01",
        "ends_on": "2025-12-31"})),
    )
    .await);
    assert!(
        show(member.clone()).await["periods"][0]["enrollment_id"].is_null(),
        "scollegata"
    );

    let changes = format!("/api/memberships/{member}/status-changes");
    for bad in [
        json!({"changed_on": "2025-09-20", "to_code": "inventato", "reason": "Ammissione"}),
        json!({"changed_on": "2099-01-01", "to_code": "new", "reason": "Ammissione"}),
        json!({"changed_on": "2025-09-20", "to_code": "new", "reason": " "}),
    ] {
        let res = call(&ctx, &c, "POST", &changes, Some(bad)).await;
        assert_eq!(
            res.body["error"]["code"], "membership.invalid",
            "{}",
            res.body
        );
    }
    let change = id(ok(call(
        &ctx,
        &c,
        "POST",
        &changes,
        Some(json!({"changed_on": "2025-09-20",
        "to_code": "new", "reason": "Stato iniziale", "ref": "Delibera 3/2025"})),
    )
    .await));
    let entry = |h: &Value| {
        h.as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == change.as_str())
            .cloned()
    };
    let item = entry(&show(member.clone()).await["history"]).unwrap();
    assert_eq!(item["changed_at"], "2025-09-19T22:00:00Z", "{item}");
    assert_eq!(item["ref"], "Delibera 3/2025");
    assert!(item["by_account_id"].is_string(), "una voce a mano");
    let res = call(
        &ctx,
        &c,
        "PUT",
        &format!("{changes}/{change}"),
        Some(json!({"changed_on": "2025-10-01",
        "from_code": "new", "to_code": "current", "reason": "Quota pagata"})),
    )
    .await;
    assert_eq!(res.status, 204, "{}", res.body);
    let item = entry(&show(member.clone()).await["history"]).unwrap();
    assert_eq!(
        (&item["changed_at"], &item["to_code"], &item["ref"]),
        (
            &json!("2025-09-30T22:00:00Z"),
            &json!("current"),
            &Value::Null
        )
    );
    let res = call(&ctx, &c, "DELETE", &format!("{changes}/{change}"), None).await;
    assert_eq!(res.status, 204);
    assert!(entry(&show(member.clone()).await["history"]).is_none());
    let gone = call(&ctx, &c, "DELETE", &format!("{changes}/{change}"), None).await;
    assert_eq!(gone.status, 404);
}

//! Presenze di un'iscrizione: le sue lezioni (passate, future, non svolte) con la presenza, e la
//! presenza segnata da lì con i permessi e i controlli del registro, una o più lezioni insieme.

use crate::common::{login, send};
use crate::offerte::{call, ok, person, structure};
use crate::portale::account_for;
use app::sql::Fetch as _;
use serde_json::{Value, json};

#[laravel::test]
async fn lezioni_e_presenze_dall_iscrizione(app: laravel::Application) {
    let ctx = crate::common::setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let guitar = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "chitarra", "name": "Chitarra",
        "offer_type_id": kind, "section_id": unit, "status": "published",
        "starts_on": "2025-11-01", "ends_on": "2027-01-31"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let teacher = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Mario",
        "last_name": "Corde", "birth_date": "1980-01-01", "email": "mario.corde@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // tre martedì passati e uno futuro
    for (dtstart, count) in [("2025-11-04T17:00:00", 3), ("2027-01-05T17:00:00", 1)] {
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{guitar}/schedules"),
            Some(json!({"dtstart": dtstart,
            "duration_minutes": 60, "rrule": format!("FREQ=WEEKLY;BYDAY=TU;COUNT={count}"),
            "staff_person_id": teacher})),
        )
        .await);
    }
    let made = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{guitar}/occurrences/generation"),
        Some(json!({})),
    )
    .await);
    assert_eq!(made["created"], 4, "{made}");
    let mut enrollments = vec![];
    for name in ["Ada", "Bea"] {
        let p = person(&ctx, &c, name, "2012-01-01").await;
        let e = ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{guitar}/enrollments"),
            Some(json!({"person_id": p})),
        )
        .await);
        enrollments.push((p, e["id"].as_str().unwrap().to_owned()));
    }
    let (bea, _) = enrollments[1].clone();
    let path = format!("/api/enrollments/{}/attendance", enrollments[0].1);
    let get = |cookie: String| {
        let (ctx, path) = (&ctx, path.clone());
        async move { call(ctx, &cookie, "GET", &path, None).await }
    };
    let put = |cookie: String, items: Value| {
        let (ctx, path) = (&ctx, path.clone());
        async move { call(ctx, &cookie, "PUT", &path, Some(json!({"items": items}))).await }
    };

    let read = ok(get(c.clone()).await);
    assert_eq!(
        read["states"][0]["code"], "present",
        "gli stati predefiniti"
    );
    let lessons = read["lessons"].as_array().unwrap();
    assert_eq!(lessons.len(), 4);
    assert!(
        lessons
            .iter()
            .all(|l| l["status"].is_null() && l["state"].is_null())
    );
    assert_eq!(lessons[0]["staff_name"], "Mario Corde");
    assert_eq!(lessons[0]["can_record"], true);
    let id = |n: usize| lessons[n]["id"].as_str().unwrap().to_owned();
    let status = |v: &Value| -> Vec<Value> {
        v["lessons"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["status"].clone())
            .collect()
    };

    // una lezione da registrare diventa svolta; Bea, nella stessa lezione, resta da segnare
    let r = put(
        c.clone(),
        json!([{"occurrence_id": id(0), "status": "present"},
        {"occurrence_id": id(1), "status": "absent", "note": "  febbre  "}]),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let read = ok(get(c.clone()).await);
    assert_eq!(
        status(&read),
        [json!("present"), json!("absent"), Value::Null, Value::Null]
    );
    assert_eq!(read["lessons"][1]["note"], "febbre");
    let first = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/occurrences/{}", id(0)),
        None,
    )
    .await);
    assert_eq!(first["occurrence"]["state"], "held");
    let bea_row = first["roster"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["person_id"] == bea.as_str())
        .unwrap();
    assert!(bea_row["status"].is_null());

    // in blocco, e null toglie la presenza
    let r = put(c.clone(), json!([{"occurrence_id": id(0), "status": "justified"},
        {"occurrence_id": id(1), "status": "present", "note": "febbre"}, {"occurrence_id": id(2), "status": "present"}])).await;
    assert_eq!(r.status, 204, "{}", r.body);
    let r = put(c.clone(), json!([{"occurrence_id": id(2), "status": null}])).await;
    assert_eq!(r.status, 204, "{}", r.body);
    let read = ok(get(c.clone()).await);
    assert_eq!(
        status(&read),
        [
            json!("justified"),
            json!("present"),
            Value::Null,
            Value::Null
        ]
    );

    // ogni cambio è nell'audit, come nel registro
    let audited: i64 = app::tenancy::run(ctx.tenant(&ctx.a).await, async || {
        app::sql::query("select count(*) from audit_log where entity = 'attendance'")
            .scalar_one()
            .await
    })
    .await
    .unwrap();
    assert!(audited >= 6, "{audited}");

    // tutto o niente: la lezione futura non si segna e annulla anche l'altra
    let r = put(
        c.clone(),
        json!([{"occurrence_id": id(2), "status": "present"},
        {"occurrence_id": id(3), "status": "present"}]),
    )
    .await;
    assert_eq!(r.status, 400, "{}", r.body);
    assert_eq!(r.body["error"]["code"], "occurrence.invalid");
    assert_eq!(status(&ok(get(c.clone()).await))[2], Value::Null);
    for bad in [
        json!([{"occurrence_id": id(2), "status": "boh"}]),
        json!([]),
    ] {
        assert_eq!(
            put(c.clone(), bad).await.body["error"]["code"],
            "occurrence.invalid"
        );
    }

    // annullata nel registro: niente presenza, e la lezione resta nell'elenco come non svolta
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/occurrences/{}/record", id(1)),
        Some(json!({"state": "cancelled_by_staff"})),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let read = ok(get(c.clone()).await);
    assert_eq!(read["lessons"].as_array().unwrap().len(), 4);
    assert_eq!(read["lessons"][1]["active"], false);
    assert_eq!(
        read["lessons"][1]["state_label"],
        "Annullata dall'insegnante"
    );
    let r = put(
        c.clone(),
        json!([{"occurrence_id": id(1), "status": "present"}]),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "occurrence.invalid", "{}", r.body);

    // la lezione di un'altra offerta non è dell'iscrizione
    let piano = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "piano", "name": "Piano",
        "offer_type_id": kind, "section_id": unit, "status": "published",
        "starts_on": "2025-11-01", "ends_on": "2025-11-30"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{piano}/schedules"),
        Some(json!({"dtstart": "2025-11-06T17:00:00",
        "duration_minutes": 60, "rrule": "FREQ=WEEKLY;BYDAY=TH;COUNT=1"})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{piano}/occurrences/generation"),
        Some(json!({})),
    )
    .await);
    let other = ok(call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/occurrences?from=2025-11-06T00:00:00Z&to=2025-11-07T00:00:00Z&offer_id={piano}"
        ),
        None,
    )
    .await);
    let r = put(
        c.clone(),
        json!([{"occurrence_id": other[0]["id"], "status": "present"}]),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "occurrence.invalid", "{}", r.body);

    // chi legge le persone ma non registra vede le lezioni senza poterle segnare; l'insegnante,
    // con lo stesso ruolo, segna le sue
    let role = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/roles",
        Some(json!({"key": "lettura", "name": "Lettura",
        "permissions": ["person.read"]})),
    )
    .await);
    let carla = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Carla",
        "last_name": "Neri", "email": "carla@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut cookies = vec![];
    for (who, email) in [
        (&carla, "carla@example.org"),
        (&teacher, "mario.corde@example.org"),
    ] {
        let cookie = account_for(&ctx, &c, who, email).await;
        let me = ok(send(&ctx.app, "GET", &ctx.a, "/api/me", Some(&cookie), None).await);
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/role-assignments",
            Some(json!({"account_id": me["account_id"], "role_id": role["id"]})),
        )
        .await);
        cookies.push(cookie);
    }
    let read = ok(get(cookies[0].clone()).await);
    assert_eq!(read["lessons"][0]["can_record"], false);
    let r = put(
        cookies[0].clone(),
        json!([{"occurrence_id": id(2), "status": "present"}]),
    )
    .await;
    assert_eq!(r.status, 404, "{}", r.body);
    assert_eq!(
        ok(get(cookies[1].clone()).await)["lessons"][0]["can_record"],
        true
    );
    let r = put(
        cookies[1].clone(),
        json!([{"occurrence_id": id(2), "status": "late"}]),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    assert_eq!(status(&ok(get(c.clone()).await))[2], json!("late"));

    // un altro ente non la vede
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let r = send(&ctx.app, "GET", &ctx.b, &path, Some(&bruno), None).await;
    assert_eq!(r.status, 404, "{}", r.body);
    let r = send(
        &ctx.app,
        "PUT",
        &ctx.b,
        &path,
        Some(&bruno),
        Some(json!({"items": [{"occurrence_id": id(2), "status": "present"}]})),
    )
    .await;
    assert_eq!(r.status, 404, "{}", r.body);
}

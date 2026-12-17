//! I ruoli Maestro (segue solo i suoi allievi) e Direttore artistico (tutte le attività in sola
//! lettura, registro e orari di tutti), come nel profilo della banda: nessuno dei due vede
//! anagrafica e pagamenti.

use crate::common::{Ctx, login, send, setup};
use crate::offers::{call, ok, person, structure};
use app::sql::Fetch as _;
use serde_json::{Value, json};

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap().to_owned()
}

/// Una persona con un account e il ruolo dato; restituisce persona e cookie.
async fn holder(ctx: &Ctx, c: &str, first: &str, role: &str) -> (String, String) {
    let email = format!("{}@scuola.example.org", first.to_lowercase());
    let p = id(&ok(call(
        ctx,
        c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": first, "last_name": "Scuola", "birth_date": "1980-01-01", "email": email})),
    )
    .await));
    let cookie = crate::portal::account_for(ctx, c, &p, &email).await;
    let me = ok(call(ctx, &cookie, "GET", "/api/me", None).await);
    ok(call(
        ctx,
        c,
        "POST",
        "/api/role-assignments",
        Some(json!({"account_id": me["account_id"], "role_id": role})),
    )
    .await);
    (p, cookie)
}

#[laravel::test]
async fn maestro_e_direttore_artistico(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let post = |path: &str, body: Value| {
        let (ctx, c, path) = (&ctx, c.clone(), path.to_owned());
        async move { ok(call(ctx, &c, "POST", &path, Some(body)).await) }
    };
    let get = |cookie: &str, path: &str| {
        let (ctx, cookie, path) = (&ctx, cookie.to_owned(), path.to_owned());
        async move { send(&ctx.app, "GET", &ctx.a, &path, Some(&cookie), None).await }
    };
    let names = |v: &Value, key: &str| {
        let mut out: Vec<String> = v
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x[key].as_str().unwrap().to_owned())
            .collect();
        out.sort();
        out
    };
    let (unit, group) = structure(&ctx, &c).await;
    let single = id(&post(
        "/api/offer-types",
        json!({"code": "lezione", "name": "Lezione", "delivery": "individual"}),
    )
    .await);
    let offer = |code: &str, kind: &str| {
        post(
            "/api/offers",
            json!({"code": code, "name": code, "offer_type_id": kind, "section_id": unit,
            "status": "published", "starts_on": "2026-12-01", "ends_on": "2026-12-31"}),
        )
    };
    let piano = id(&offer("pianoforte", &single).await);
    let choir = id(&offer("coro", &group).await);

    // i permessi sono quelli del profilo della banda
    let teacher = id(&post(
        "/api/roles",
        json!({"key": "maestro", "name": "Maestro", "reach": "own",
        "permissions": ["offer.read", "recovery.grant"]}),
    )
    .await);
    let director = id(&post(
        "/api/roles",
        json!({"key": "direttore-artistico", "name": "Direttore", "reach": "all",
        "permissions": ["offer.read", "occurrence.record", "assignment.write", "recovery.grant"]}),
    )
    .await);
    let (mara, mara_c) = holder(&ctx, &c, "Mara", &teacher).await;
    let (lia, _) = holder(&ctx, &c, "Lia", &teacher).await;
    let (_, dir_c) = holder(&ctx, &c, "Dino", &director).await;

    // Ada e Bea al pianoforte, una per maestra, che sono entrambe insegnanti del corso; Cai al coro
    let mut enrolled = vec![];
    for (first, course) in [("Ada", &piano), ("Bea", &piano), ("Cai", &choir)] {
        let p = person(&ctx, &c, first, "2012-01-01").await;
        enrolled.push(id(&post(
            &format!("/api/offers/{course}/enrollments"),
            json!({"person_id": p}),
        )
        .await));
    }
    let put = |cookie: &str, path: String, body: Value| {
        let (ctx, cookie) = (&ctx, cookie.to_owned());
        async move { call(ctx, &cookie, "PUT", &path, Some(body)).await }
    };
    ok(put(
        &c,
        format!("/api/offers/{piano}/teachers"),
        json!({"person_ids": [mara, lia]}),
    )
    .await);

    // il direttore assegna maestra e orario, anche nei corsi collettivi, ma non tocca l'offerta
    for (enrollment, staff, hour) in [(&enrolled[0], &mara, 16), (&enrolled[1], &lia, 17)] {
        let made = call(
            &ctx,
            &dir_c,
            "POST",
            &format!("/api/enrollments/{enrollment}/assignments"),
            Some(
                json!({"staff_person_id": staff, "dtstart": format!("2026-12-02T{hour}:00:00"),
                "duration_minutes": 30, "rrule": "FREQ=WEEKLY;BYDAY=WE"}),
            ),
        )
        .await;
        assert_eq!(made.status, 201, "{}", made.body);
    }
    ok(put(
        &dir_c,
        format!("/api/offers/{choir}/teachers"),
        json!({"person_ids": [lia]}),
    )
    .await);
    let schedule = json!({"dtstart": "2026-12-03T18:00:00", "duration_minutes": 60,
        "rrule": "FREQ=WEEKLY;BYDAY=TH", "staff_person_id": lia});
    let path = format!("/api/offers/{choir}/schedules");
    ok(call(&ctx, &dir_c, "POST", &path, Some(schedule.clone())).await);
    ok(call(
        &ctx,
        &dir_c,
        "POST",
        &format!("/api/offers/{choir}/occurrences/generation"),
        Some(json!({})),
    )
    .await);
    let detail = ok(get(&dir_c, &format!("/api/offers/{choir}")).await);
    let edit = put(
        &dir_c,
        format!("/api/offers/{choir}"),
        detail["offer"].clone(),
    )
    .await;
    assert_eq!(edit.status, 403, "{}", edit.body);
    assert_eq!(
        names(&ok(get(&dir_c, "/api/teachers").await), "name"),
        ["Lia Scuola", "Mara Scuola"]
    );

    // le attività: tutte per il direttore, solo la sua per la maestra
    assert_eq!(
        names(&ok(get(&dir_c, "/api/offers").await), "name"),
        ["coro", "pianoforte"]
    );
    assert_eq!(
        names(&ok(get(&mara_c, "/api/offers").await), "name"),
        ["pianoforte"]
    );
    for path in ["", "/teachers", "/schedules", "/enrollments"] {
        let r = get(&mara_c, &format!("/api/offers/{choir}{path}")).await;
        assert_eq!(r.status, 404, "{path}: {}", r.body);
    }
    // gli iscritti: la maestra vede la sua allieva, non quella dell'altra
    let path = format!("/api/offers/{piano}/enrollments");
    assert_eq!(
        names(&ok(get(&dir_c, &path).await), "first_name"),
        ["Ada", "Bea"]
    );
    assert_eq!(names(&ok(get(&mara_c, &path).await), "first_name"), ["Ada"]);

    // il registro: tutto per il direttore, le sue lezioni per la maestra
    let month = "from=2026-12-01T00:00:00Z&to=2027-01-01T00:00:00Z";
    let mine = ok(get(&mara_c, &format!("/api/occurrences?{month}")).await);
    assert!(
        mine.as_array()
            .unwrap()
            .iter()
            .all(|o| o["pupil_name"] == "Ada Grest"),
        "{mine}"
    );
    let all = ok(get(&dir_c, &format!("/api/occurrences?{month}")).await);
    let of = |pupil: Value| {
        all.as_array()
            .unwrap()
            .iter()
            .find(|o| o["pupil_name"] == pupil)
            .map(id)
            .unwrap()
    };
    let (ada, bea, cai) = (
        of(json!("Ada Grest")),
        of(json!("Bea Grest")),
        of(Value::Null),
    );
    let held = json!({"state": "held"});
    let record = |o: &str| format!("/api/occurrences/{o}/record");
    for (cookie, lesson, status) in [
        (&mara_c, &ada, 204),
        (&mara_c, &bea, 404),
        (&mara_c, &cai, 404),
        (&dir_c, &bea, 204),
        (&dir_c, &cai, 204),
    ] {
        let r = put(cookie, record(lesson), held.clone()).await;
        assert_eq!(r.status, status, "{}", r.body);
    }
    assert_eq!(
        get(&mara_c, &format!("/api/occurrences/{bea}"))
            .await
            .status,
        404
    );

    // chi tiene una lezione collettiva dal solo orario ne vede l'elenco
    let (sara, sara_c) = holder(&ctx, &c, "Sara", &teacher).await;
    ok(call(&ctx, &dir_c, "POST", &format!("/api/offers/{choir}/occurrences"),
        Some(json!({"starts_at": "2026-12-05T10:00:00", "duration_minutes": 60, "staff_person_id": sara}))).await);
    let hers = ok(get(&sara_c, &format!("/api/occurrences?{month}")).await);
    let lesson = ok(get(&sara_c, &format!("/api/occurrences/{}", id(&hers[0]))).await);
    assert_eq!(names(&lesson["roster"], "first_name"), ["Cai"]);

    // `occurrence.record` in un ruolo che segue i suoi non apre le lezioni degli altri
    ok(put(
        &c,
        format!("/api/roles/{teacher}"),
        json!({"key": "maestro", "name": "Maestro", "reach": "own",
        "permissions": ["offer.read", "person.read", "occurrence.record", "assignment.write"]}),
    )
    .await);
    assert_eq!(put(&mara_c, record(&bea), held).await.status, 404);
    assert_eq!(
        get(&mara_c, &format!("/api/occurrences/{bea}"))
            .await
            .status,
        404
    );
    assert_eq!(
        names(&ok(get(&mara_c, "/api/offers").await), "name"),
        ["pianoforte"]
    );
    let r = call(
        &ctx,
        &mara_c,
        "POST",
        &format!("/api/offers/{choir}/schedules"),
        Some(schedule),
    )
    .await;
    assert_eq!(r.status, 403, "{}", r.body);

    // né anagrafica né pagamenti per il direttore
    for path in [
        "/api/persons".to_owned(),
        "/api/structure".to_owned(),
        format!("/api/offers/{piano}/prices"),
        format!("/api/enrollments/{}", enrolled[0]),
    ] {
        assert_eq!(get(&dir_c, &path).await.status, 403, "{path}");
    }
    let me = ok(get(&dir_c, "/api/me").await);
    assert_eq!(me["permissions"].as_array().unwrap().len(), 4, "{me}");
}

/// Inventario, staff e banca leggono la struttura: basta `person.read`, ma l'IBAN resta a chi la gestisce.
#[laravel::test]
async fn struttura_letta_dalla_segreteria(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    structure(&ctx, &c).await;
    let tenant = ctx.tenant(&ctx.a).await;
    app::tenancy::run(tenant, async || {
        app::sql::query("update legal_entity set sepa_iban = 'IT60X0542811101000000123456'")
            .exec()
            .await?;
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
    let role = id(&ok(call(
        &ctx,
        &c,
        "POST",
        "/api/roles",
        Some(json!({"key": "sportello", "name": "Sportello", "reach": "all", "permissions": ["person.read"]})),
    )
    .await));
    let (_, desk) = holder(&ctx, &c, "Sara", &role).await;
    let iban = async |cookie: &str| {
        ok(call(&ctx, cookie, "GET", "/api/structure", None).await)["legal_entities"][0]["sepa_iban"]
            .clone()
    };
    assert_eq!(iban(&desk).await, Value::Null);
    assert_eq!(iban(&c).await, "IT60X0542811101000000123456");
}

//! Le iscrizioni come elenco filtrato (Iscritti) e come pagina di dettaglio: insegnante e giorno
//! delle lezioni, minorenni, comune, scelte e add-on, pagamenti e ordine; valori non validi e
//! altro ente.

use crate::common::{login, send, setup};
use crate::offers::{call, ok, person, structure};
use serde_json::{Value, json};

fn names(page: &Value) -> Vec<String> {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["first_name"].as_str().unwrap().to_owned())
        .collect()
}

#[laravel::test]
async fn filtri_e_dettaglio_delle_iscrizioni(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "chitarra",
        "name": "Chitarra", "offer_type_id": kind, "section_id": unit, "status": "published",
        "starts_on": "2026-12-01", "ends_on": "2027-06-30"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/options"),
        Some(json!({"options": [
        {"code": "livello", "label": "Livello", "min_choices": 0, "max_choices": 1, "choices": [
            {"code": "base", "label": "Base"}, {"code": "avanzato", "label": "Avanzato"}]}]})),
    )
    .await);
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/offers/{offer}"), None).await);
    let base = detail["options"][0]["choices"][0]["id"].clone();
    let person = |first: &'static str, birth: &'static str, city: &'static str| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first,
                "last_name": "Lista", "birth_date": birth, "city": city})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let ada = person("Ada", "2015-03-01", "Sona").await;
    let bruno = person("Bruno", "1990-05-01", "Verona").await;
    let mario = person("Mario", "1980-01-01", "Verona").await;
    let enroll = |p: String, choices: Value| {
        let (ctx, c, path) = (&ctx, c.clone(), format!("/api/offers/{offer}/enrollments"));
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                &path,
                Some(json!({"person_id": p, "choices": choices})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let ada_e = enroll(ada, json!([base])).await;
    enroll(bruno, json!([])).await;
    // Ada ha Mario il lunedì (7 dicembre 2026)
    let made = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/enrollments/{ada_e}/assignments"),
        Some(
            json!({"staff_person_id": mario, "dtstart": "2026-12-07T16:00:00",
            "duration_minutes": 30, "rrule": "FREQ=WEEKLY;BYDAY=MO"}),
        ),
    )
    .await;
    assert_eq!(made.status, 201, "{}", made.body);

    let list = |query: String| {
        let (ctx, c, offer) = (&ctx, &c, &offer);
        async move {
            call(
                ctx,
                c,
                "GET",
                &format!("/api/enrollments?offer={offer}&{query}"),
                None,
            )
            .await
        }
    };
    let all = ok(list(String::new()).await);
    assert_eq!(names(&all), ["Ada", "Bruno"]);
    assert_eq!(all["items"][0]["teacher_name"], "Mario Lista");
    assert_eq!(all["items"][0]["weekdays"], json!([1]));
    assert_eq!(all["items"][0]["minor"], true);
    let only = |q: &'static str| {
        let list = &list;
        async move { names(&ok(list(q.to_owned()).await)) }
    };
    assert_eq!(only("").await.len(), 2);
    assert_eq!(only("status=").await.len(), 2, "stato vuoto: nessun filtro");
    assert_eq!(names(&ok(list(format!("teacher={mario}")).await)), ["Ada"]);
    assert_eq!(only("weekday=1").await, ["Ada"]);
    assert!(only("weekday=2").await.is_empty());
    assert_eq!(only("minor=true").await, ["Ada"]);
    assert_eq!(only("minor=false").await, ["Bruno"]);
    assert_eq!(only("city=verona").await, ["Bruno"]);
    assert_eq!(
        names(&ok(list(format!("choice={}", base.as_str().unwrap())).await)),
        ["Ada"]
    );
    assert_eq!(only("channel=desk").await, ["Ada", "Bruno"]);
    assert!(only("channel=online").await.is_empty());
    assert_eq!(only("member=false").await, ["Ada", "Bruno"]);
    assert_eq!(
        only("payment=settled").await,
        ["Ada", "Bruno"],
        "niente addebiti"
    );
    assert_eq!(only("from=2000-01-01&to=2999-12-31").await.len(), 2);
    assert!(only("from=2999-01-01").await.is_empty());
    assert_eq!(only("sort=-name").await, ["Bruno", "Ada"]);
    // «Nessuno»: chi non ha insegnante, giorno, scelta di un'opzione; Ada li ha, Bruno no
    for q in [
        "empty=teacher",
        "empty=weekday",
        "empty=teacher,weekday",
        "empty=category&city=verona",
    ] {
        assert_eq!(only(q).await, ["Bruno"], "{q}");
    }
    assert!(only("empty=city").await.is_empty());
    assert_eq!(only("empty=season").await, ["Ada", "Bruno"]);
    let option = detail["options"][0]["id"].as_str().unwrap();
    assert_eq!(
        names(&ok(list(format!("empty_options={option}")).await)),
        ["Bruno"]
    );
    for bad in [
        "empty=insegnante",
        "empty_options=uno",
        "empty_options=00000000-0000-0000-0000-000000000001",
        "weekday=8",
        "payment=forse",
        "missing=altro",
        "channel=fax",
        "sort=eta",
        "minor=boh",
        "from=2026-1-5",
    ] {
        assert_eq!(list(bad.to_owned()).await.status, 400, "{bad}");
    }

    // il dettaglio: la stessa riga, i fatti e le scelte
    let show = ok(call(&ctx, &c, "GET", &format!("/api/enrollments/{ada_e}"), None).await);
    assert_eq!(show["enrollment"]["teacher_name"], "Mario Lista");
    assert_eq!(show["enrollment"]["lesson_rrule"], "FREQ=WEEKLY;BYDAY=MO");
    assert_eq!(show["choices"][0]["choice"], "Base");
    assert_eq!(show["facts"]["section_name"], "Oratorio");
    let activity = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/enrollments/{ada_e}/activity"),
        None,
    )
    .await);
    let entities: Vec<&str> = activity
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["entity"].as_str().unwrap())
        .collect();
    assert!(
        entities.contains(&"enrollment") && entities.contains(&"assignment"),
        "{entities:?}"
    );

    // senza `person.read` niente; dall'altro ente l'iscrizione non c'è e l'elenco è vuoto
    let senza = crate::members::limited(&ctx, &c, "contabile", &["payment.record"]).await;
    for path in [
        format!("/api/enrollments/{ada_e}"),
        "/api/enrollments".to_owned(),
    ] {
        assert_eq!(
            call(&ctx, &senza, "GET", &path, None).await.status,
            403,
            "{path}"
        );
    }
    let altro = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let get_b = |path: String| {
        let (ctx, altro) = (&ctx, altro.clone());
        async move { send(&ctx.app, "GET", &ctx.b, &path, Some(&altro), None).await }
    };
    assert_eq!(get_b(format!("/api/enrollments/{ada_e}")).await.status, 404);
    assert_eq!(
        get_b(format!("/api/enrollments/{ada_e}/activity"))
            .await
            .status,
        404
    );
    assert_eq!(get_b("/api/enrollments".to_owned()).await.body["total"], 0);

    // in blocco da Iscritti: lo stesso insegnante a tutti, poi il ritiro; i ritirati non si approvano
    let ids: Vec<Value> = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].clone())
        .collect();
    let batch = |body: Value| {
        let (ctx, c) = (&ctx, c.clone());
        async move { call(ctx, &c, "POST", "/api/enrollments/batch", Some(body)).await }
    };
    let assigned = ok(batch(json!({"enrollment_ids": ids, "action": "assign",
        "staff_person_id": mario, "valid_from": "2026-12-01"}))
    .await);
    assert_eq!(assigned["done"], json!(ids));
    assert_eq!(
        names(&ok(list(format!("teacher={mario}")).await)),
        ["Ada", "Bruno"]
    );
    let no_reason = batch(json!({"enrollment_ids": ids, "action": "withdraw"})).await;
    assert_eq!(no_reason.body["error"]["code"], "enrollment.bulk_invalid");
    let gone = ok(batch(
        json!({"enrollment_ids": ids, "action": "withdraw", "reason": "trasferiti"}),
    )
    .await);
    assert_eq!(gone["done"], json!(ids));
    let again = ok(batch(
        json!({"enrollment_ids": [ids[0], uuid::Uuid::nil()], "action": "approve"}),
    )
    .await);
    assert_eq!(
        again["skipped"],
        json!([{"id": ids[0], "reason": "enrollment.status"}, {"id": uuid::Uuid::nil(), "reason": "not_found"}])
    );
}

#[laravel::test]
async fn filtri_per_scelte_e_add_on(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = |code: &'static str| {
        let (ctx, c, unit, kind) = (&ctx, c.clone(), unit.clone(), kind.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                "/api/offers",
                Some(json!({"code": code, "name": code, "offer_type_id": kind,
                "section_id": unit, "status": "published"})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let (course, theory) = (offer("chitarra").await, offer("teoria").await);
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{course}/options"),
        Some(json!({"options": [
            {"code": "strumento", "label": "Strumento", "min_choices": 0, "max_choices": 1,
             "choices": [{"code": "classica", "label": "Classica"},
                         {"code": "elettrica", "label": "Elettrica"}]},
            {"code": "noleggio", "label": "Noleggio", "min_choices": 0, "max_choices": 1,
             "choices": [{"code": "si", "label": "Sì"}]}]})),
    )
    .await);
    let set = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{course}/addons"),
        Some(json!({"addon_offer_ids": [theory]})),
    )
    .await;
    assert_eq!(set.status, 204);
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/offers/{course}"), None).await);
    let id = |o: usize, ch: usize| {
        detail["options"][o]["choices"][ch]["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (classica, elettrica, noleggio) = (id(0, 0), id(0, 1), id(1, 0));
    let enroll = |offer: String, who: String, choices: Value, parent: Option<String>| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                &format!("/api/offers/{offer}/enrollments"),
                Some(json!({"person_id": who, "choices": choices,
                "parent_enrollment_id": parent})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    let bruno = person(&ctx, &c, "Bruno", "1990-01-01").await;
    let carla = person(&ctx, &c, "Carla", "1990-01-01").await;
    let ada_e = enroll(
        course.clone(),
        ada.clone(),
        json!([classica, noleggio]),
        None,
    )
    .await;
    enroll(theory.clone(), ada, json!([]), Some(ada_e)).await;
    enroll(course.clone(), bruno, json!([elettrica]), None).await;
    enroll(course.clone(), carla, json!([]), None).await;

    let list = |query: String| {
        let (ctx, c) = (&ctx, &c);
        async move { call(ctx, c, "GET", &format!("/api/enrollments?{query}"), None).await }
    };
    let only = |query: String| {
        let list = &list;
        async move { names(&ok(list(query).await)) }
    };
    // fra le scelte della stessa opzione basta una, fra opzioni diverse servono tutte
    assert_eq!(
        only(format!("choices={classica},{elettrica}")).await,
        ["Ada", "Bruno"]
    );
    assert_eq!(
        only(format!("choices={elettrica},{noleggio}")).await,
        Vec::<String>::new()
    );
    assert_eq!(
        only(format!("choices={classica},{noleggio}")).await,
        ["Ada"]
    );
    // «no» vale fra le iscrizioni dell'offerta dell'opzione: l'add-on (teoria) resta fuori
    assert_eq!(
        only(format!("no_choices={noleggio}")).await,
        ["Bruno", "Carla"]
    );
    assert_eq!(only(format!("addons={theory}")).await, ["Ada"]);
    assert_eq!(
        only(format!("no_addons={theory}")).await,
        ["Bruno", "Carla"]
    );
    assert_eq!(
        only(format!(
            "offer={course}&no_addons={theory}&no_choices={noleggio}&choices={elettrica}"
        ))
        .await,
        ["Bruno"]
    );
    let facets = ok(call(&ctx, &c, "GET", "/api/enrollments/facets", None).await);
    let options = facets["options"].as_array().unwrap();
    assert_eq!(options.len(), 2);
    assert_eq!(options[0]["label"], "Strumento");
    assert_eq!(options[0]["offer_id"], json!(course));
    assert_eq!(options[0]["choices"][1]["label"], "Elettrica");
    assert_eq!(facets["addons"][0]["addon_offer_id"], json!(theory));
    assert_eq!(facets["addons"][0]["offer_id"], json!(course));

    // un id che non si legge o che l'ente non ha è un 400; un add-on non è una scelta
    let unknown = "01a2617a-2946-76d4-b010-000000000000";
    for bad in [
        "choices=boh".to_owned(),
        format!("choices={classica},x"),
        format!("no_choices={unknown}"),
        format!("addons={unknown}"),
        format!("no_addons={course}"),
        format!("choices={theory}"),
    ] {
        assert_eq!(list(bad.clone()).await.status, 400, "{bad}");
    }

    // l'altro ente non vede le opzioni né può filtrare con le scelte di questo
    let altro = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let get_b = |path: String| {
        let (ctx, altro) = (&ctx, altro.clone());
        async move { send(&ctx.app, "GET", &ctx.b, &path, Some(&altro), None).await }
    };
    let facets_b = get_b("/api/enrollments/facets".to_owned()).await;
    assert_eq!(facets_b.body["options"], json!([]));
    assert_eq!(facets_b.body["addons"], json!([]));
    assert_eq!(
        get_b(format!("/api/enrollments?choices={classica}"))
            .await
            .status,
        400
    );
    assert_eq!(
        get_b(format!("/api/enrollments?addons={theory}"))
            .await
            .status,
        400
    );
    assert_eq!(get_b("/api/enrollments".to_owned()).await.body["total"], 0);
}

#[laravel::test]
async fn iscrizioni_concluse_a_fine_offerta(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = |code: &'static str, ends: &'static str| {
        let (ctx, c, unit, kind) = (&ctx, c.clone(), unit.clone(), kind.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                "/api/offers",
                Some(json!({"code": code, "name": code,
                "offer_type_id": kind, "section_id": unit, "status": "published",
                "starts_on": "2024-09-01", "ends_on": ends})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let old = offer("vecchia", "2025-06-30").await;
    let open = offer("aperta", "2099-06-30").await;
    let ada = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ada", "last_name": "Fine"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for o in [&old, &open] {
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{o}/enrollments"),
            Some(json!({"person_id": ada})),
        )
        .await);
    }
    let tenant = ctx.tenant(&ctx.a).await;
    let done = app::tenancy::run(tenant, async || {
        app::actions::completions::complete_ended().await
    })
    .await
    .unwrap();
    assert_eq!(done, 1);
    let status = |o: String| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            let page = ok(call(
                ctx,
                &c,
                "GET",
                &format!("/api/enrollments?offer={o}&status="),
                None,
            )
            .await);
            (
                page["items"][0]["status"].clone(),
                page["items"][0]["ended_on"].clone(),
            )
        }
    };
    assert_eq!(status(old.clone()).await.0, "completed");
    assert_eq!(status(open.clone()).await.0, "active");
}

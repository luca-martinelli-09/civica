//! Le iscrizioni come elenco filtrato (Iscritti) e come pagina di dettaglio: insegnante e giorno
//! delle lezioni, minorenni, comune, scelte, pagamenti e ordine; valori non validi e altro ente.

use crate::common::{login, send, setup};
use crate::offerte::{call, ok, structure};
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
    for bad in [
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
    let senza = crate::soci::limited(&ctx, &c, "contabile", &["payment.record"]).await;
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
}

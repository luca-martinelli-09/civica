//! Registro: un calendario settimanale genera le lezioni dell'offerta, salta quelle con l'aula
//! chiusa e non mette l'insegnante in due posti; l'insegnante vede e registra le sue, con
//! presenze e argomento, e chi è sospeso quel giorno non è nell'elenco.

use crate::common::{login, send, setup};
use crate::offers::{call, ok, person, structure};
use crate::portal::account_for;
use app::sql::{self, Fetch as _};
use serde_json::{Value, json};

#[laravel::test]
async fn lezioni_dal_calendario_e_registro(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = |code: &str| {
        let body = json!({"code": code, "name": code, "offer_type_id": kind, "section_id": unit,
            "status": "published", "starts_on": "2026-12-01", "ends_on": "2026-12-31"});
        let (ctx, c) = (&ctx, c.clone());
        async move {
            ok(call(ctx, &c, "POST", "/api/offers", Some(body)).await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let guitar = offer("chitarra").await;
    let piano = offer("pianoforte").await;
    let room = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/spaces",
        Some(json!({"section_id": unit, "code": "aula-1", "name": "Aula 1"})),
    )
    .await)["id"]
        .clone();
    let teacher = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Mario", "last_name": "Corde",
        "birth_date": "1980-01-01", "email": "mario.corde@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();

    // il martedì alle 17 in aula 1; l'8 dicembre l'aula è chiusa
    ok(call(&ctx, &c, "POST", &format!("/api/offers/{guitar}/schedules"), Some(json!({"dtstart": "2026-12-01T17:00:00",
        "duration_minutes": 60, "rrule": "FREQ=WEEKLY;BYDAY=TU", "space_id": room, "staff_person_id": teacher}))).await);
    ok(call(&ctx, &c, "POST", &format!("/api/spaces/{}/closures", room.as_str().unwrap()), Some(json!({
        "starts_at": "2026-12-08T00:00:00+01:00", "ends_at": "2026-12-09T00:00:00+01:00", "reason": "Immacolata"}))).await);
    let generate = |o: &str| {
        let (ctx, c, path) = (
            &ctx,
            c.clone(),
            format!("/api/offers/{o}/occurrences/generation"),
        );
        async move { ok(call(ctx, &c, "POST", &path, Some(json!({}))).await) }
    };
    let made = generate(&guitar).await;
    assert_eq!(made["created"], 4);
    assert_eq!(
        made["skipped"],
        json!([{"starts_at": "2026-12-08T16:00:00Z", "reason": "space.busy"}])
    );
    assert_eq!(generate(&guitar).await["created"], 0, "ripetibile");

    // pianoforte con lo stesso insegnante alle 17:30: c'è solo l'8, quando la chitarra salta
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{piano}/schedules"),
        Some(json!({"dtstart": "2026-12-01T17:30:00",
        "duration_minutes": 45, "rrule": "FREQ=WEEKLY;BYDAY=TU", "staff_person_id": teacher})),
    )
    .await);
    let made = generate(&piano).await;
    assert_eq!(made["created"], 1);
    assert_eq!(made["skipped"].as_array().unwrap().len(), 4);
    assert_eq!(made["skipped"][0]["reason"], "occurrence.staff_busy");
    let bad = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{piano}/schedules"),
        Some(json!({"dtstart": "2026-12-01T17:30:00",
        "duration_minutes": 45, "rrule": "FREQ=SOMETIMES"})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "occurrence.invalid");

    // due allievi; Bea è sospesa dal 14 al 20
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
    ok(call(&ctx, &c, "POST", &format!("/api/enrollments/{}/suspension", enrollments[1].1),
        Some(json!({"starts_on": "2026-12-14", "ends_on": "2026-12-20", "reason": "Gita scolastica"}))).await);

    // l'insegnante, senza ruoli, vede le sue
    let mario = account_for(&ctx, &c, &teacher, "mario.corde@example.org").await;
    let as_mario = |method: &'static str, path: String, body: Option<Value>| {
        let (ctx, mario) = (&ctx, mario.clone());
        async move { send(&ctx.app, method, &ctx.a, &path, Some(&mario), body).await }
    };
    let mine = ok(as_mario(
        "GET",
        "/api/occurrences?from=2026-12-01T00:00:00Z&to=2027-01-01T00:00:00Z&mine=true".into(),
        None,
    )
    .await);
    let mine = mine.as_array().unwrap();
    let names: Vec<&str> = mine
        .iter()
        .map(|o| o["offer_name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["chitarra", "pianoforte", "chitarra", "chitarra", "chitarra"]
    );
    let id = |n: usize| mine[n]["id"].as_str().unwrap().to_owned();

    let roster = |v: &Value| -> Vec<String> {
        v["roster"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["first_name"].as_str().unwrap().to_owned())
            .collect()
    };
    let first = ok(as_mario("GET", format!("/api/occurrences/{}", id(0)), None).await);
    assert_eq!(roster(&first), ["Ada", "Bea"]);
    assert_eq!(first["can_record"], true);
    let fifteenth = ok(as_mario("GET", format!("/api/occurrences/{}", id(2)), None).await);
    assert_eq!(roster(&fifteenth), ["Ada"], "Bea è sospesa");

    // registra la prima lezione: Ada presente, Bea assente, argomento
    let wrong = as_mario(
        "PUT",
        format!("/api/occurrences/{}/record", id(0)),
        Some(json!({"state":"held","recorded_by":uuid::Uuid::new_v4()})),
    )
    .await;
    assert_eq!(wrong.status, 403);
    let r = as_mario("PUT", format!("/api/occurrences/{}/record", id(0)), Some(json!({"state": "held",
        "attendances": [{"person_id": enrollments[0].0, "status": "present"}, {"person_id": enrollments[1].0, "status": "absent"}],
        "content": {"topic": "Accordi di la"}, "private_note": "Ada pronta per il saggio"}))).await;
    assert_eq!(r.status, 204, "{}", r.body);
    // dal telefono senza rete la stessa registrazione può arrivare due volte: nessun doppione
    let again = as_mario("PUT", format!("/api/occurrences/{}/record", id(0)), Some(json!({"state": "held",
        "attendances": [{"person_id": enrollments[0].0, "status": "present"}, {"person_id": enrollments[1].0, "status": "absent"}],
        "content": {"topic": "Accordi di la"}, "private_note": "Ada pronta per il saggio"}))).await;
    assert_eq!(again.status, 204);
    let first = ok(as_mario("GET", format!("/api/occurrences/{}", id(0)), None).await);
    assert_eq!(first["occurrence"]["state"], "held");
    assert_eq!(
        first["roster"].as_array().unwrap().len(),
        2,
        "una riga per persona"
    );
    assert_eq!(first["content"]["topic"], "Accordi di la");
    assert_eq!(first["roster"][1]["status"], "absent");
    let wrong = as_mario(
        "PUT",
        format!("/api/occurrences/{}/record", id(0)),
        Some(json!({"state": "held",
        "attendances": [{"person_id": enrollments[0].0, "status": "boh"}]})),
    )
    .await;
    assert_eq!(wrong.body["error"]["code"], "occurrence.invalid");

    // annullata dall'insegnante il 22: l'aula torna libera
    let r = as_mario(
        "PUT",
        format!("/api/occurrences/{}/record", id(3)),
        Some(json!({"state": "cancelled_by_staff"})),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let closed = call(&ctx, &c, "POST", &format!("/api/spaces/{}/closures", room.as_str().unwrap()), Some(json!({
        "starts_at": "2026-12-22T16:00:00Z", "ends_at": "2026-12-22T17:00:00Z", "reason": "Assemblea"}))).await;
    assert_eq!(closed.status, 201, "{}", closed.body);

    // ognuno dei due ha diritto al recupero, che il recupero del 23 consuma
    let cancelled = ok(as_mario("GET", format!("/api/occurrences/{}", id(3)), None).await);
    assert_eq!(cancelled["open_credits"], 2);
    let recovery = as_mario(
        "POST",
        format!("/api/occurrences/{}/recovery", id(3)),
        Some(json!({
        "starts_at": "2026-12-23T16:00:00Z", "ends_at": "2026-12-23T17:00:00Z"})),
    )
    .await;
    assert_eq!(recovery.status, 201, "{}", recovery.body);
    let recovery = recovery.body["id"].as_str().unwrap().to_owned();
    let made = ok(as_mario("GET", format!("/api/occurrences/{recovery}"), None).await);
    assert_eq!(roster(&made), ["Ada", "Bea"]);
    assert_eq!(
        (
            made["occurrence"]["origin"].as_str(),
            made["recovers"].as_str()
        ),
        (Some("recovery"), Some(id(3).as_str()))
    );
    assert_eq!(
        made["occurrence"]["space_name"], "Aula 1",
        "di norma nell'aula della lezione"
    );
    let cancelled = ok(as_mario("GET", format!("/api/occurrences/{}", id(3)), None).await);
    assert_eq!(
        (
            cancelled["open_credits"].as_i64(),
            cancelled["recovered_by"][0].as_str()
        ),
        (Some(0), Some(recovery.as_str()))
    );
    let again = as_mario(
        "POST",
        format!("/api/occurrences/{}/recovery", id(3)),
        Some(json!({
        "starts_at": "2026-12-24T16:00:00Z", "ends_at": "2026-12-24T17:00:00Z"})),
    )
    .await;
    assert_eq!(
        again.body["error"]["code"], "occurrence.invalid",
        "un recupero solo"
    );

    // ore di dicembre: una lezione svolta, una annullata; il resto è ancora da fare
    let hours = ok(call(
        &ctx,
        &c,
        "GET",
        "/api/staff-hours?from=2026-12-01T00:00:00Z&to=2027-01-01T00:00:00Z",
        None,
    )
    .await);
    assert_eq!(
        (
            hours[0]["staff_name"].as_str(),
            hours[0]["held"].as_i64(),
            hours[0]["held_minutes"].as_i64(),
            hours[0]["not_held"].as_i64()
        ),
        (Some("Mario Corde"), Some(1), Some(60), Some(1))
    );

    // la mamma di Ada vede nel portale il suo registro: presenza e argomento, non la nota privata
    let mom = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Pia", "last_name": "Grest",
        "birth_date": "1980-01-01", "email": "pia.grest@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mom, "ward_id": enrollments[0].0, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    let pia = account_for(&ctx, &c, &mom, "pia.grest@example.org").await;
    let lessons = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!(
            "/api/portal/people/{}/register?from=2026-12-01T00:00:00Z&to=2027-01-01T00:00:00Z",
            enrollments[0].0
        ),
        Some(&pia),
        None,
    )
    .await
    .body;
    let lessons = lessons.as_array().unwrap();
    assert_eq!(lessons.len(), 5, "1, 15, 22, il recupero del 23, 29");
    let first = lessons.last().unwrap();
    assert_eq!(
        (
            first["attendance"].as_str(),
            first["content"]["topic"].as_str()
        ),
        (Some("Presente"), Some("Accordi di la"))
    );
    assert!(
        !lessons.iter().any(|l| l.to_string().contains("saggio")),
        "niente nota privata"
    );
    let other = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!(
            "/api/portal/people/{}/register?from=2026-12-01T00:00:00Z&to=2027-01-01T00:00:00Z",
            enrollments[1].0
        ),
        Some(&pia),
        None,
    )
    .await;
    assert_eq!(other.status, 404, "Bea non è sua figlia");

    // la scheda di Ada in segreteria: iscrizioni e registro; niente da un altro ente o dal portale
    let ada = &enrollments[0].0;
    let mine = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ada}/enrollments"),
        None,
    )
    .await);
    assert!(
        mine.as_array()
            .unwrap()
            .iter()
            .any(|e| e["offer_name"] == "chitarra"),
        "{mine}"
    );
    let register = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ada}/register?from=2026-12-01T00:00:00Z&to=2027-01-01T00:00:00Z"),
        None,
    )
    .await);
    assert_eq!(register.as_array().unwrap().len(), 5);
    assert_eq!(
        register.as_array().unwrap().last().unwrap()["attendance"],
        "Presente"
    );
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    for path in [
        format!("/api/persons/{ada}/enrollments"),
        format!("/api/persons/{ada}/register?from=2026-12-01T00:00:00Z&to=2027-01-01T00:00:00Z"),
    ] {
        let r = send(&ctx.app, "GET", &ctx.b, &path, Some(&bruno), None).await;
        assert_eq!(r.status, 404, "{path} di un altro ente");
        let r = send(&ctx.app, "GET", &ctx.a, &path, Some(&pia), None).await;
        assert!(
            r.status == 403 || r.status == 404,
            "{path} dal portale: {}",
            r.status
        );
    }

    // la segreteria vede anche la nota privata solo se può registrare
    let office = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/occurrences/{}", id(0)),
        None,
    )
    .await);
    assert_eq!(office["private_note"], "Ada pronta per il saggio");
}

#[laravel::test]
async fn allievo_di_chitarra_col_suo_maestro(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let post = |path: &str, body: Value| {
        let (ctx, c, path) = (&ctx, c.clone(), path.to_owned());
        async move {
            ok(call(ctx, &c, "POST", &path, Some(body)).await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    // il profilo "scuola di musica": elenco Strumenti e campo "strumenti insegnati" dello staff
    let list = post("/api/option-lists", json!({"code": "strumenti", "name": "Strumenti",
        "items": [{"code": "chitarra", "label": "Chitarra"}, {"code": "pianoforte", "label": "Pianoforte"}]})).await;
    let group = post(
        "/api/custom-field-groups",
        json!({"code": "staff", "name": "Staff"}),
    )
    .await;
    post("/api/custom-fields", json!({"group_id": group, "key": "strumenti_insegnati", "label": "Strumenti insegnati",
        "type": "multi_choice", "privacy_class": "common", "read_roles": [], "option_list_id": list})).await;
    let offer = post("/api/offers", json!({"code": "individuale", "name": "Lezione individuale", "offer_type_id": kind,
        "section_id": unit, "status": "published", "starts_on": "2026-12-01", "ends_on": "2026-12-31"})).await;
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/options"), Some(json!({"options": [
        {"code": "strumento", "label": "Strumento", "min_choices": 1, "max_choices": 1, "choices": [
            {"code": "chitarra", "label": "Chitarra"}, {"code": "pianoforte", "label": "Pianoforte"}]}]}))).await);
    // nel catalogo delle regole di prezzo le opzioni e i campi personalizzati hanno il loro nome
    let catalog = ok(call(&ctx, &c, "GET", "/api/price-rules/catalog", None).await);
    let label = |field: &str| {
        catalog
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["field"] == field)
            .unwrap()["label"]
            .clone()
    };
    assert_eq!(label("enrollment.choices.strumento"), "Strumento");
    assert_eq!(label("custom.strumenti_insegnati"), "Strumenti insegnati");
    assert!(label("person.age").is_null());
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/offers/{offer}"), None).await);
    let choice = |code: &str| {
        detail["options"][0]["choices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|ch| ch["code"] == code)
            .unwrap()["id"]
            .clone()
    };
    let teacher = |first: &str, teaches: &str| {
        let (ctx, c, first, teaches) = (&ctx, c.clone(), first.to_owned(), teaches.to_owned());
        async move {
            let p = person(ctx, &c, &first, "1980-01-01").await;
            let r = call(
                ctx,
                &c,
                "PUT",
                &format!("/api/persons/{p}/custom"),
                Some(json!({"values": {"strumenti_insegnati": [teaches]}})),
            )
            .await;
            assert!(r.status.is_success(), "{}", r.body);
            p
        }
    };
    let mario = teacher("Mario", "chitarra").await;
    let enroll = |name: &str, instrument: &str| {
        let (ctx, c, name, choice) = (&ctx, c.clone(), name.to_owned(), choice(instrument));
        let path = format!("/api/offers/{offer}/enrollments");
        async move {
            let p = person(ctx, &c, &name, "2012-01-01").await;
            ok(call(
                ctx,
                &c,
                "POST",
                &path,
                Some(json!({"person_id": p, "choices": [choice]})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let ada = enroll("Ada", "chitarra").await;
    enroll("Bea", "pianoforte").await;

    let assign = |staff: &str, dtstart: &str, rule: &str| {
        let (ctx, c) = (&ctx, c.clone());
        let body = json!({"staff_person_id": staff, "dtstart": dtstart, "duration_minutes": 30, "rrule": rule});
        let path = format!("/api/enrollments/{ada}/assignments");
        async move { call(ctx, &c, "POST", &path, Some(body)).await }
    };
    let made = assign(&mario, "2026-12-07T16:00:00", "FREQ=WEEKLY;BYDAY=MO").await;
    assert_eq!(made.status, 201, "{}", made.body);
    assert_eq!(made.body["created"], 4, "7, 14, 21, 28");

    let lessons = |c: String| {
        let path = format!(
            "/api/occurrences?from=2026-12-01T00:00:00Z&to=2027-01-01T00:00:00Z&offer_id={offer}"
        );
        let ctx = &ctx;
        async move {
            ok(call(ctx, &c, "GET", &path, None).await)
                .as_array()
                .unwrap()
                .clone()
        }
    };
    let first = lessons(c.clone()).await[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let only_ada = ok(call(&ctx, &c, "GET", &format!("/api/occurrences/{first}"), None).await);
    let names: Vec<&str> = only_ada["roster"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["first_name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["Ada"],
        "nella lezione individuale solo l'allieva assegnata"
    );
    assert_eq!(
        call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/occurrences/{first}/record"),
            Some(json!({"state": "held"}))
        )
        .await
        .status,
        204
    );

    // dal 23 passa al mercoledì: il 21 resta, il 28 sparisce, arrivano 23 e 30
    let moved = assign(&mario, "2026-12-23T15:00:00", "FREQ=WEEKLY;BYDAY=WE").await;
    assert_eq!(moved.body["created"], 2, "{}", moved.body);
    let days: Vec<String> = lessons(c.clone())
        .await
        .iter()
        .map(|o| o["starts_at"].as_str().unwrap()[..10].to_owned())
        .collect();
    assert_eq!(
        days,
        [
            "2026-12-07",
            "2026-12-14",
            "2026-12-21",
            "2026-12-23",
            "2026-12-30"
        ]
    );
    let history = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/enrollments/{ada}/assignments"),
        None,
    )
    .await);
    assert_eq!(
        (
            history[0]["valid_from"].as_str(),
            history[1]["valid_to"].as_str()
        ),
        (Some("2026-12-23"), Some("2026-12-22")),
        "lo storico resta"
    );
}

#[laravel::test]
async fn assenza_avvisata_dal_portale_e_recupero(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    // corso con recupero per assenza: 24 ore di preavviso, uno a quadrimestre
    let kind = ok(call(&ctx, &c, "POST", "/api/offer-types", Some(json!({"code": "corso", "name": "Corso",
        "delivery": "group", "occurrence_policy": {"absence_recovery": true, "notice_hours": 24, "max_per_period": 1}}))).await)["id"].clone();
    let offer = ok(call(&ctx, &c, "POST", "/api/offers", Some(json!({"code": "teoria", "name": "Teoria", "offer_type_id": kind,
        "section_id": unit, "status": "published", "starts_on": "2027-01-04", "ends_on": "2027-01-31"}))).await)["id"]
        .as_str().unwrap().to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/schedules"),
        Some(json!({"dtstart": "2027-01-04T17:00:00",
        "duration_minutes": 60, "rrule": "FREQ=WEEKLY;BYDAY=MO"})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/occurrences/generation"),
        Some(json!({})),
    )
    .await);
    let ada = person(&ctx, &c, "Ada", "2012-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": ada})),
    )
    .await);
    let mom = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Pia", "last_name": "Grest",
        "birth_date": "1980-01-01", "email": "pia.teoria@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mom, "ward_id": ada, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    let pia = account_for(&ctx, &c, &mom, "pia.teoria@example.org").await;
    let lessons = ok(call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/occurrences?from=2027-01-01T00:00:00Z&to=2027-02-01T00:00:00Z&offer_id={offer}"
        ),
        None,
    )
    .await);
    let lesson = |n: usize| lessons[n]["id"].as_str().unwrap().to_owned();
    let notify = |n: usize| {
        let (ctx, pia, body) = (
            &ctx,
            pia.clone(),
            json!({"occurrence_id": lesson(n), "note": "Febbre"}),
        );
        let path = format!("/api/portal/people/{ada}/absences");
        async move {
            send(&ctx.app, "POST", &ctx.a, &path, Some(&pia), Some(body))
                .await
                .body
        }
    };
    let first = notify(0).await;
    assert_eq!(
        (first["recovery"].as_bool(), first["expires_on"].as_str()),
        (Some(true), Some("2027-04-30"))
    );
    assert_eq!(
        notify(1).await["recovery"],
        false,
        "uno solo a quadrimestre"
    );

    // il maestro registra la lezione con Ada giustificata: il diritto resta
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/occurrences/{}/record", lesson(0)),
        Some(json!({"state": "held",
        "attendances": [{"person_id": ada, "status": "justified"}]})),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let detail = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/occurrences/{}", lesson(0)),
        None,
    )
    .await);
    assert_eq!(
        (
            detail["roster"][0]["notified"].as_bool(),
            detail["roster"][0]["recovery"].as_str()
        ),
        (Some(true), Some("open"))
    );

    // fuori regola lo concede chi ha `recovery.grant`, una volta
    let granted = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/occurrences/{}/recovery-grants", lesson(1)),
        Some(json!({"person_id": ada})),
    )
    .await;
    assert_eq!(granted.status, 201, "{}", granted.body);
    let again = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/occurrences/{}/recovery-grants", lesson(1)),
        Some(json!({"person_id": ada})),
    )
    .await;
    assert_eq!(again.body["error"]["code"], "occurrence.invalid");
    let open = |pia: String| {
        let path = format!("/api/portal/people/{ada}/recoveries");
        let ctx = &ctx;
        async move {
            send(&ctx.app, "GET", &ctx.a, &path, Some(&pia), None)
                .await
                .body
        }
    };
    let reasons: Vec<String> = open(pia.clone())
        .await
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["reason"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(reasons, ["absence_with_notice", "granted"]);

    // passata la scadenza, il worker lo fa decadere
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    app::tenancy::run(tenant, async || {
        sql::query(
            "update recovery_credit set expires_on = '2026-01-01' where reason = 'absence_with_notice'",
        )
        .exec()
        .await
    })
    .await
    .unwrap();
    app::actions::recoveries::expire().await.unwrap();
    assert_eq!(
        open(pia).await.as_array().unwrap().len(),
        1,
        "resta quello concesso"
    );
}

#[laravel::test]
async fn lezioni_fuori_calendario(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let kind = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offer-types",
        Some(json!({"code": "lezione", "name": "Lezione individuale", "delivery": "individual"})),
    )
    .await));
    // nessun orario e nessuna assegnazione: le lezioni si registrano quando capitano
    let offer = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "canto", "name": "Canto",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await));
    let enroll = |name: &str| {
        let (ctx, c, name) = (&ctx, c.clone(), name.to_owned());
        let path = format!("/api/offers/{offer}/enrollments");
        async move {
            let p = person(ctx, &c, &name, "2012-01-01").await;
            id(ok(call(
                ctx,
                &c,
                "POST",
                &path,
                Some(json!({"person_id": p})),
            )
            .await))
        }
    };
    let ada = enroll("Ada").await;
    enroll("Bea").await;
    let teacher = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Mario",
        "last_name": "Voce", "birth_date": "1980-01-01", "email": "mario.voce@example.org"})),
    )
    .await));
    let add = |c: String, body: Value| {
        let (ctx, path) = (&ctx, format!("/api/offers/{offer}/occurrences"));
        async move { call(ctx, &c, "POST", &path, Some(body)).await }
    };

    let no_pupil = add(
        c.clone(),
        json!({"starts_at": "2026-12-03T18:00:00", "duration_minutes": 45,
        "staff_person_id": teacher}),
    )
    .await;
    assert_eq!(
        no_pupil.body["error"]["code"], "occurrence.invalid",
        "individuale: serve l'allievo"
    );
    let lesson = id(ok(add(
        c.clone(),
        json!({"starts_at": "2026-12-03T18:00:00", "duration_minutes": 45,
        "staff_person_id": teacher, "enrollment_id": ada}),
    )
    .await));
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/occurrences/{lesson}"), None).await);
    assert_eq!(detail["occurrence"]["origin"], "extra");
    assert_eq!(detail["occurrence"]["starts_at"], "2026-12-03T17:00:00Z");
    assert_eq!(detail["occurrence"]["pupil_name"], "Ada Grest");
    let roster: Vec<&str> = detail["roster"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["first_name"].as_str().unwrap())
        .collect();
    assert_eq!(roster, ["Ada"], "nell'elenco solo l'allievo della lezione");
    let busy = add(
        c.clone(),
        json!({"starts_at": "2026-12-03T18:30:00", "duration_minutes": 30,
        "staff_person_id": teacher, "enrollment_id": ada}),
    )
    .await;
    assert_eq!(busy.body["error"]["code"], "occurrence.staff_busy");

    // registrata non si toglie più; una inserita per sbaglio sì
    let state = detail["states"][0]["code"].clone();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/occurrences/{lesson}/record"),
        Some(json!({"state": state})),
    )
    .await);
    let gone = call(
        &ctx,
        &c,
        "DELETE",
        &format!("/api/occurrences/{lesson}"),
        None,
    )
    .await;
    assert_eq!(gone.body["error"]["code"], "occurrence.invalid");
    let wrong = id(ok(add(
        c.clone(),
        json!({"starts_at": "2026-12-04T18:00:00", "duration_minutes": 30,
        "staff_person_id": teacher, "enrollment_id": ada}),
    )
    .await));
    assert_eq!(
        call(
            &ctx,
            &c,
            "DELETE",
            &format!("/api/occurrences/{wrong}"),
            None
        )
        .await
        .status,
        204
    );

    // l'insegnante che insegna già nell'offerta registra le sue, non quelle degli altri
    let mario = account_for(&ctx, &c, &teacher, "mario.voce@example.org").await;
    let own = add(
        mario.clone(),
        json!({"starts_at": "2026-12-10T18:00:00", "duration_minutes": 30,
        "enrollment_id": ada}),
    )
    .await;
    assert_eq!(own.status, 201, "{}", own.body);
    let other = add(
        mario,
        json!({"starts_at": "2026-12-11T18:00:00", "duration_minutes": 30,
        "staff_person_id": detail["roster"][0]["person_id"], "enrollment_id": ada}),
    )
    .await;
    assert_eq!(other.status, 403);
}

#[laravel::test]
async fn insegnanti_senza_orario(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, group) = structure(&ctx, &c).await;
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let single = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offer-types",
        Some(json!({"code": "lezione", "name": "Lezione individuale", "delivery": "individual"})),
    )
    .await));
    let offer = |code: &str, kind: &str| {
        let body = json!({"code": code, "name": code, "offer_type_id": kind, "section_id": unit,
            "status": "published", "starts_on": "2026-12-01", "ends_on": "2026-12-31"});
        let (ctx, c) = (&ctx, c.clone());
        async move { id(ok(call(ctx, &c, "POST", "/api/offers", Some(body)).await)) }
    };
    let piano = offer("pianoforte", &single).await;
    let choir = offer("coro", &group).await;
    let enroll = |o: String, name: &'static str| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            let p = person(ctx, &c, name, "2012-01-01").await;
            id(ok(call(
                ctx,
                &c,
                "POST",
                &format!("/api/offers/{o}/enrollments"),
                Some(json!({"person_id": p})),
            )
            .await))
        }
    };
    let ada = enroll(piano.clone(), "Ada").await;
    enroll(choir.clone(), "Bea").await;
    enroll(choir.clone(), "Cai").await;
    let teacher = |first: &'static str| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            let email = format!("{}.maestra@example.org", first.to_lowercase());
            let p = id(ok(call(
                ctx,
                &c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first, "last_name": "Maestra",
                "birth_date": "1980-01-01", "email": email})),
            )
            .await));
            let cookie = account_for(ctx, &c, &p, &email).await;
            (p, cookie)
        }
    };
    let (mara, mara_c) = teacher("Mara").await;
    let (lia, lia_c) = teacher("Lia").await;

    // la segreteria assegna l'allieva alla maestra, senza orario: nessuna lezione
    let path = format!("/api/enrollments/{ada}/assignments");
    let none = ok(call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(json!({"staff_person_id": mara})),
    )
    .await);
    assert_eq!(none["created"], 0);
    assert!(ok(call(&ctx, &c, "GET", &path, None).await)[0]["dtstart"].is_null());
    let half = call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(json!({"staff_person_id": mara, "dtstart": "2026-12-02T17:00:00"})),
    )
    .await;
    assert_eq!(
        half.body["error"]["code"], "occurrence.invalid",
        "orario senza durata"
    );

    // la maestra vede l'allieva da sistemare e mette lei l'orario
    let mine = ok(call(&ctx, &mara_c, "GET", "/api/teaching", None).await);
    assert_eq!(mine["pupils"][0]["person_name"], "Ada Grest");
    assert!(mine["pupils"][0]["dtstart"].is_null());
    let set = ok(call(
        &ctx,
        &mara_c,
        "POST",
        &path,
        Some(
            json!({"staff_person_id": mara, "dtstart": "2026-12-02T17:00:00",
        "duration_minutes": 30, "rrule": "FREQ=WEEKLY;BYDAY=WE"}),
        ),
    )
    .await);
    assert_eq!(set["created"], 5);
    let other = call(
        &ctx,
        &mara_c,
        "POST",
        &path,
        Some(
            json!({"staff_person_id": lia, "dtstart": "2026-12-03T17:00:00",
        "duration_minutes": 30}),
        ),
    )
    .await;
    assert_eq!(other.status, 403, "non passa l'allieva a un'altra");

    // il corso collettivo ha la sua insegnante: mette il calendario e genera le lezioni, con tutti
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{choir}/teachers"),
        Some(json!({"person_ids": [lia]})),
    )
    .await);
    assert_eq!(
        ok(call(
            &ctx,
            &c,
            "GET",
            &format!("/api/offers/{choir}/teachers"),
            None
        )
        .await)[0]["name"],
        "Lia Maestra"
    );
    let course = ok(call(&ctx, &lia_c, "GET", "/api/teaching", None).await);
    assert_eq!(course["courses"][0]["enrolled"], 2);
    assert_eq!(course["courses"][0]["schedules"], 0);
    let schedules = format!("/api/offers/{choir}/schedules");
    let not_hers = call(
        &ctx,
        &lia_c,
        "POST",
        &schedules,
        Some(
            json!({"dtstart": "2026-12-05T10:00:00", "duration_minutes": 60,
        "rrule": "FREQ=WEEKLY;BYDAY=SA"}),
        ),
    )
    .await;
    assert_eq!(not_hers.status, 403, "il calendario è suo");
    ok(call(
        &ctx,
        &lia_c,
        "POST",
        &schedules,
        Some(
            json!({"dtstart": "2026-12-05T10:00:00", "duration_minutes": 60,
        "rrule": "FREQ=WEEKLY;BYDAY=SA", "staff_person_id": lia}),
        ),
    )
    .await);
    let made = ok(call(
        &ctx,
        &lia_c,
        "POST",
        &format!("/api/offers/{choir}/occurrences/generation"),
        Some(json!({})),
    )
    .await);
    assert_eq!(made["created"], 4);
    let extra = id(ok(call(
        &ctx,
        &lia_c,
        "POST",
        &format!("/api/offers/{choir}/occurrences"),
        Some(json!({"starts_at": "2026-12-09T18:00:00", "duration_minutes": 60})),
    )
    .await));
    let detail = ok(call(
        &ctx,
        &lia_c,
        "GET",
        &format!("/api/occurrences/{extra}"),
        None,
    )
    .await);
    assert_eq!(
        detail["roster"].as_array().unwrap().len(),
        2,
        "tutti gli iscritti fra presenti e assenti"
    );
    assert_eq!(detail["can_record"], true);
}

#[laravel::test]
async fn festivita_nel_registro(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let offer = id(ok(call(&ctx, &c, "POST", "/api/offers", Some(json!({"code": "coro", "name": "Coro",
        "offer_type_id": kind, "section_id": unit, "status": "published", "starts_on": "2026-12-01", "ends_on": "2026-12-31"}))).await));
    // le vacanze di Natale prima del calendario, il martedì alle 17
    let natale = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/holidays",
        Some(json!({"starts_on": "2026-12-23", "ends_on": "2027-01-06",
        "name": "Vacanze di Natale"})),
    )
    .await));
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/schedules"),
        Some(json!({"dtstart": "2026-12-01T17:00:00",
        "duration_minutes": 60, "rrule": "FREQ=WEEKLY;BYDAY=TU"})),
    )
    .await);
    assert_eq!(
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/occurrences/generation"),
            Some(json!({}))
        )
        .await)["created"],
        5
    );
    let states = || {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            let list = ok(call(
                ctx,
                &c,
                "GET",
                "/api/occurrences?from=2026-12-01T00:00:00Z&to=2027-01-01T00:00:00Z",
                None,
            )
            .await);
            list.as_array()
                .unwrap()
                .iter()
                .map(|o| {
                    (
                        o["starts_at"].as_str().unwrap()[..10].to_owned(),
                        o["state"].as_str().map(str::to_owned),
                        o["id"].as_str().unwrap().to_owned(),
                    )
                })
                .collect::<Vec<_>>()
        }
    };
    let now = states().await;
    assert_eq!(
        now.iter()
            .filter(|s| s.1.as_deref() == Some("holiday"))
            .map(|s| s.0.as_str())
            .collect::<Vec<_>>(),
        ["2026-12-29"]
    );

    // le nazionali dell'anno: l'8 dicembre (martedì) diventa festività; Natale e S. Stefano ci sono già
    let added = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/holidays/national",
        Some(json!({"year": 2026})),
    )
    .await);
    assert_eq!(added, 10);
    let year = ok(call(&ctx, &c, "GET", "/api/holidays?year=2026", None).await);
    let immacolata = year
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["starts_on"] == "2026-12-08")
        .unwrap()
        .clone();
    assert_eq!(immacolata["lessons"], 1);
    let dec8 = states()
        .await
        .into_iter()
        .find(|s| s.0 == "2026-12-08")
        .unwrap();
    assert_eq!(dec8.1.as_deref(), Some("holiday"));

    // l'insegnante la fa lo stesso: resta svolta anche togliendo la festività; le altre tornano
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/occurrences/{}/record", dec8.2),
        Some(json!({"state": "held"})),
    )
    .await);
    assert_eq!(
        call(
            &ctx,
            &c,
            "DELETE",
            &format!("/api/holidays/{}", immacolata["id"].as_str().unwrap()),
            None
        )
        .await
        .status,
        204
    );
    assert_eq!(
        call(&ctx, &c, "DELETE", &format!("/api/holidays/{natale}"), None)
            .await
            .status,
        204
    );
    let after = states().await;
    assert_eq!(
        after
            .iter()
            .find(|s| s.0 == "2026-12-08")
            .unwrap()
            .1
            .as_deref(),
        Some("held")
    );
    assert_eq!(
        after.iter().find(|s| s.0 == "2026-12-29").unwrap().1,
        None,
        "torna da registrare"
    );
    // una lezione fuori calendario in un giorno di festa resta da registrare: è voluta
    let extra = id(ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/occurrences"),
        Some(json!({"starts_at": "2026-12-25T10:00:00", "duration_minutes": 60})),
    )
    .await));
    assert!(ok(call(&ctx, &c, "GET", &format!("/api/occurrences/{extra}"), None).await)["occurrence"]["state"].is_null());
}

#[laravel::test]
async fn formule_e_lezioni_collettive(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let offer = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "sarabanda", "name": "Sarabanda",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await));
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/options"), Some(json!({"options": [
        {"code": "formula", "label": "Formula", "min_choices": 1, "max_choices": 1, "choices": [
            {"code": "completa", "label": "Individuale e collettiva", "price_cents": 27000},
            {"code": "individuale", "label": "Solo individuale", "price_cents": 27000, "in_group_lessons": false},
            {"code": "insieme", "label": "Solo collettiva", "price_cents": 9000}]}]}))).await);
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/offers/{offer}"), None).await);
    let choices = detail["options"][0]["choices"].as_array().unwrap().clone();
    assert_eq!(
        choices
            .iter()
            .map(|ch| ch["in_group_lessons"].as_bool().unwrap())
            .collect::<Vec<_>>(),
        [true, false, true]
    );
    let enroll = |name: &'static str, code: &'static str| {
        let (ctx, c, choice) = (
            &ctx,
            c.clone(),
            choices.iter().find(|ch| ch["code"] == code).unwrap()["id"].clone(),
        );
        let path = format!("/api/offers/{offer}/enrollments");
        async move {
            let p = person(ctx, &c, name, "2012-01-01").await;
            id(ok(call(
                ctx,
                &c,
                "POST",
                &path,
                Some(json!({"person_id": p, "choices": [choice]})),
            )
            .await))
        }
    };
    enroll("Ada", "completa").await;
    let bea = enroll("Bea", "individuale").await;
    enroll("Cai", "insieme").await;
    let roster = |body: Value| {
        let (ctx, c, path) = (&ctx, c.clone(), format!("/api/offers/{offer}/occurrences"));
        async move {
            let o = id(ok(call(ctx, &c, "POST", &path, Some(body)).await));
            let d = ok(call(ctx, &c, "GET", &format!("/api/occurrences/{o}"), None).await);
            let mut names: Vec<String> = d["roster"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r["first_name"].as_str().unwrap().to_owned())
                .collect();
            names.sort();
            names
        }
    };
    assert_eq!(
        roster(json!({"starts_at": "2026-12-05T10:00:00", "duration_minutes": 60})).await,
        ["Ada", "Cai"],
        "nella collettiva non c'è chi fa solo l'individuale"
    );
    assert_eq!(roster(json!({"starts_at": "2026-12-06T10:00:00", "duration_minutes": 30, "enrollment_id": bea})).await, ["Bea"]);
}

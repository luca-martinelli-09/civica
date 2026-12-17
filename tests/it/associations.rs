//! Le funzioni per le associazioni: avvisi ai gruppi, registro infortuni, presenze col QR, dati per
//! il RASD, riquadri del cruscotto.

use crate::common::{Ctx, login, send, setup};
use crate::offers::{call, ok, person, structure};
use crate::portal::account_for;
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};
use uuid::Uuid;

fn id(v: &Value) -> String {
    v["id"].as_str().unwrap().to_owned()
}

struct School {
    /// Cookie della segreteria.
    c: String,
    unit: String,
    offer: String,
    /// La bambina iscritta e sua madre.
    ada: String,
    mom: String,
}

/// Un corso con Ada iscritta e sua madre Pia come tutrice che riceve le comunicazioni.
async fn school(ctx: &Ctx, mail: &str) -> School {
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(ctx, &c).await;
    let offer = id(&ok(call(
        ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "pallavolo", "name": "Pallavolo", "offer_type_id": kind, "section_id": unit,
                    "status": "published", "starts_on": "2026-01-01", "ends_on": "2027-12-31"})),
    )
    .await));
    let ada = person(ctx, &c, "Ada", "2015-05-05").await;
    ok(call(
        ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": ada})),
    )
    .await);
    let mom = id(&ok(call(
        ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Pia", "last_name": "Grest", "birth_date": "1980-01-01", "email": mail})),
    )
    .await));
    ok(call(ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mom, "ward_id": ada, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    School {
        c,
        unit,
        offer,
        ada,
        mom,
    }
}

/// Una lezione del corso che comincia fra `minutes` minuti e dura un'ora.
async fn lesson(ctx: &Ctx, offer: &str, minutes: i32) -> String {
    let offer: Uuid = offer.parse().unwrap();
    tenancy::run(ctx.tenant(&ctx.a).await, async || {
        sql::query(
            "insert into occurrence (offer_id, origin, starts_at, ends_at)
             select $1, 'extra', d, d + interval '1 hour'
             from (select (now() at time zone 'utc') + make_interval(mins => $2) as d) x returning id",
        )
        .bind(offer)
        .bind(minutes)
        .scalar_one::<Uuid>()
        .await
    })
    .await
    .unwrap()
    .to_string()
}

#[laravel::test]
async fn avviso_una_email_per_indirizzo_e_storico(app: laravel::Application) {
    let ctx = setup(&app).await;
    let s = school(&ctx, "pia.avvisi@example.org").await;
    // un fratello con la stessa madre: l'email resta una
    let leo = person(&ctx, &s.c, "Leo", "2017-01-01").await;
    ok(call(&ctx, &s.c, "POST", "/api/guardianships", Some(json!({"guardian_id": s.mom, "ward_id": leo, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    ok(call(
        &ctx,
        &s.c,
        "POST",
        &format!("/api/offers/{}/enrollments", s.offer),
        Some(json!({"person_id": leo})),
    )
    .await);
    let pia = account_for(&ctx, &s.c, &s.mom, "pia.avvisi@example.org").await;

    for (kind, target) in [("offer", &s.offer), ("section", &s.unit)] {
        let p = ok(call(
            &ctx,
            &s.c,
            "POST",
            "/api/announcement-previews",
            Some(json!({"audience_kind": kind, "audience_id": target})),
        )
        .await);
        assert_eq!(
            (p["people"].as_i64(), p["emails"].as_i64()),
            (Some(2), Some(1)),
            "{p}"
        );
        assert_eq!(p["addresses"][0]["email"], "pia.avvisi@example.org");
    }
    let notice = |kind: &str, target: Value| {
        json!({"title": "Palestra chiusa", "body": "Domani niente lezione.\nCi vediamo giovedì.",
               "audience_kind": kind, "audience_id": target})
    };
    ok(call(
        &ctx,
        &s.c,
        "POST",
        "/api/announcements",
        Some(notice("offer", json!(s.offer))),
    )
    .await);
    // un pubblico senza nessuno, uno sconosciuto, o `all` con un id non partono
    for bad in [
        notice("group", json!(Uuid::new_v4())),
        notice("offer", Value::Null),
        notice("all", json!(s.offer)),
        notice("tutti", Value::Null),
    ] {
        let r = call(&ctx, &s.c, "POST", "/api/announcements", Some(bad)).await;
        assert_eq!(
            r.body["error"]["code"], "announcement.invalid",
            "{}",
            r.body
        );
    }
    // chi spegne gli avvisi non riceve l'email, ma li ritrova nel portale
    ok(call(
        &ctx,
        &pia,
        "PUT",
        "/api/portal/notification-preferences",
        Some(json!({"category": "news", "enabled": false})),
    )
    .await);
    ok(call(
        &ctx,
        &s.c,
        "POST",
        "/api/announcements",
        Some(notice("offer", json!(s.offer))),
    )
    .await);
    let history = ok(call(&ctx, &s.c, "GET", "/api/announcements", None).await);
    let emails: Vec<_> = history
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["emails"].as_i64().unwrap())
        .collect();
    assert_eq!(emails, [0, 1], "{history}");
    assert_eq!(history[0]["audience_name"], "Pallavolo");
    let queued: i64 = tenancy::run(ctx.tenant(&ctx.a).await, async || {
        sql::query(
            "select count(*) from message where template = 'announcement' and status <> 'skipped'",
        )
        .scalar_one()
        .await
    })
    .await
    .unwrap();
    assert_eq!(queued, 1);
    let seen = ok(call(&ctx, &pia, "GET", "/api/portal/announcements", None).await);
    assert_eq!(seen.as_array().unwrap().len(), 2);
    // una famiglia non manda avvisi
    let r = call(
        &ctx,
        &pia,
        "POST",
        "/api/announcements",
        Some(notice("all", Value::Null)),
    )
    .await;
    assert_eq!(r.status, 403, "{}", r.body);
}

/// Il giorno di oggi in Italia, spostato di `days`.
fn day(days: i64) -> String {
    (tenancy::today_offline() + chrono::Duration::days(days)).to_string()
}

#[laravel::test]
async fn avviso_solo_nell_area_riservata(app: laravel::Application) {
    let ctx = setup(&app).await;
    let s = school(&ctx, "pia.portale@example.org").await;
    let pia = account_for(&ctx, &s.c, &s.mom, "pia.portale@example.org").await;
    let seen = async || {
        ok(call(&ctx, &pia, "GET", "/api/portal/announcements", None).await)
            .as_array()
            .unwrap()
            .clone()
    };
    let saved = |path: String, body: Value| {
        let (ctx, c) = (&ctx, &s.c);
        async move { call(ctx, c, "PUT", &path, Some(body)).await }
    };
    // un corso ancora senza iscritti: si pubblica lo stesso
    let show = ok(call(&ctx, &s.c, "GET", &format!("/api/offers/{}", s.offer), None).await);
    let other = id(&ok(call(
        &ctx,
        &s.c,
        "POST",
        "/api/offers",
        Some(json!({"code": "scacchi", "name": "Scacchi", "offer_type_id": show["offer"]["offer_type_id"],
                    "section_id": s.unit, "status": "published"})),
    )
    .await));
    let mut notice = json!({"title": "Saggio", "body": "Sabato alle 18.", "audience_kind": "offer",
        "audience_id": other, "send_email": false, "featured": true,
        "visible_from": day(0), "visible_until": day(0)});
    let made = id(&ok(call(
        &ctx,
        &s.c,
        "POST",
        "/api/announcements",
        Some(notice.clone()),
    )
    .await));
    let path = format!("/api/announcements/{made}");
    let row = ok(call(&ctx, &s.c, "GET", &path, None).await);
    assert_eq!(
        (
            row["people"].as_i64(),
            row["emails"].as_i64(),
            &row["updated_at"]
        ),
        (Some(0), Some(0), &Value::Null),
        "{row}"
    );
    let stored: (i64, i64) = tenancy::run(ctx.tenant(&ctx.a).await, async || {
        sql::query(
            "select (select count(*) from message where template = 'announcement'),
                    (select count(*) from announcement_recipient)",
        )
        .one()
        .await
    })
    .await
    .unwrap();
    assert_eq!(stored, (0, 0), "niente email né destinatari");

    // Ada non è nel pubblico; iscritta dopo la pubblicazione, la famiglia lo vede
    assert!(seen().await.is_empty());
    ok(call(
        &ctx,
        &s.c,
        "POST",
        &format!("/api/offers/{other}/enrollments"),
        Some(json!({"person_id": s.ada})),
    )
    .await);
    let now = seen().await;
    assert_eq!(now.len(), 1);
    assert_eq!(
        (
            &now[0]["featured"],
            &now[0]["send_email"],
            &now[0]["visible_until"]
        ),
        (&json!(true), &json!(false), &json!(day(0)))
    );

    // fuori dal periodo non c'è; senza date c'è sempre
    for (from, until, count) in [
        (json!(day(1)), Value::Null, 0),
        (Value::Null, json!(day(-1)), 0),
        (Value::Null, Value::Null, 1),
    ] {
        notice["visible_from"] = from;
        notice["visible_until"] = until;
        ok(saved(path.clone(), notice.clone()).await);
        assert_eq!(seen().await.len(), count, "{notice}");
    }
    // si cambia tutto, anche il pubblico
    notice["title"] = json!("Saggio rinviato");
    notice["audience_kind"] = json!("all");
    notice["audience_id"] = Value::Null;
    ok(saved(path.clone(), notice.clone()).await);
    let row = ok(call(&ctx, &s.c, "GET", &path, None).await);
    assert_eq!(row["title"], "Saggio rinviato");
    assert!(row["people"].as_i64().unwrap() >= 1 && row["updated_at"].is_string());

    for (key, value) in [
        ("visible_until", json!(day(-5))),
        ("send_email", json!(true)),
        ("title", json!("  ")),
        ("audience_id", json!(other)),
    ] {
        let mut bad = notice.clone();
        bad["visible_from"] = json!(day(0));
        bad[key] = value;
        let r = saved(path.clone(), bad).await;
        assert_eq!(r.status, 400, "{key}: {}", r.body);
    }
    // un pubblico che non esiste non si pubblica
    let mut bad = notice.clone();
    bad["audience_kind"] = json!("group");
    bad["audience_id"] = json!(Uuid::new_v4());
    let r = call(&ctx, &s.c, "POST", "/api/announcements", Some(bad)).await;
    assert_eq!(
        r.body["error"]["code"], "announcement.invalid",
        "{}",
        r.body
    );

    // una famiglia non li gestisce
    for method in ["GET", "DELETE"] {
        assert_eq!(call(&ctx, &pia, method, &path, None).await.status, 403);
    }
    assert_eq!(
        call(&ctx, &pia, "PUT", &path, Some(notice.clone()))
            .await
            .status,
        403
    );
    ok(call(&ctx, &s.c, "DELETE", &path, None).await);
    assert!(seen().await.is_empty());
    for r in [
        call(&ctx, &s.c, "GET", &path, None).await,
        call(&ctx, &s.c, "DELETE", &path, None).await,
        saved(path.clone(), notice).await,
    ] {
        assert_eq!(r.status, 404, "{}", r.body);
    }
}

#[laravel::test]
async fn avviso_per_email_cambia_solo_periodo_e_primo_piano(app: laravel::Application) {
    let ctx = setup(&app).await;
    let s = school(&ctx, "pia.primo@example.org").await;
    let pia = account_for(&ctx, &s.c, &s.mom, "pia.primo@example.org").await;
    // `send_email` assente: per email, come prima
    let mut notice = json!({"title": "Gita", "body": "Si parte alle 8.", "audience_kind": "offer",
        "audience_id": s.offer});
    let made = id(&ok(call(
        &ctx,
        &s.c,
        "POST",
        "/api/announcements",
        Some(notice.clone()),
    )
    .await));
    let path = format!("/api/announcements/{made}");
    for (until, featured) in [(day(0), true), (day(-1), false)] {
        notice["featured"] = json!(true);
        notice["visible_until"] = json!(until);
        ok(call(&ctx, &s.c, "PUT", &path, Some(notice.clone())).await);
        // resta sempre nel portale; in primo piano solo nel periodo
        let seen = ok(call(&ctx, &pia, "GET", "/api/portal/announcements", None).await);
        assert_eq!(seen[0]["featured"], json!(featured), "{seen}");
    }
    for (key, value) in [
        ("title", json!("Gita rinviata")),
        ("body", json!("Si parte alle 9.")),
        ("audience_id", json!(s.unit)),
        ("send_email", json!(false)),
    ] {
        let mut bad = notice.clone();
        bad[key] = value;
        let r = call(&ctx, &s.c, "PUT", &path, Some(bad)).await;
        assert_eq!(
            r.body["error"]["code"], "announcement.invalid",
            "{key}: {}",
            r.body
        );
        assert!(r.body["error"]["detail"].is_string(), "{}", r.body);
    }
    let r = call(&ctx, &s.c, "DELETE", &path, None).await;
    assert_eq!(r.status, 400, "{}", r.body);
    let history = ok(call(&ctx, &s.c, "GET", "/api/announcements", None).await);
    assert_eq!(
        (history[0]["emails"].as_i64(), &history[0]["title"]),
        (Some(1), &json!("Gita"))
    );
}

#[laravel::test]
async fn attivita_e_spazi_in_primo_piano(app: laravel::Application) {
    let ctx = setup(&app).await;
    let s = school(&ctx, "pia.vetrina@example.org").await;
    let pia = account_for(&ctx, &s.c, &s.mom, "pia.vetrina@example.org").await;
    let kind = ok(call(&ctx, &s.c, "GET", &format!("/api/offers/{}", s.offer), None).await)["offer"]["offer_type_id"].clone();
    let space = id(&ok(call(
        &ctx,
        &s.c,
        "POST",
        "/api/spaces",
        Some(json!({"name": "Concerto", "code": "concerto", "section_id": s.unit, "active": true})),
    )
    .await));
    let offer = json!({"code": "pallavolo", "name": "Pallavolo", "offer_type_id": kind, "section_id": s.unit,
        "status": "published"});
    let settings = json!({"status": "published", "kind": "event", "rates": []});
    // il campo assente (client vecchi, MCP) lascia com'è; `false` lo toglie
    for (sent, shown) in [
        (None, false),
        (Some(true), true),
        (None, true),
        (Some(false), false),
    ] {
        for (path, body) in [
            (format!("/api/offers/{}", s.offer), &offer),
            (format!("/api/spaces/{space}/booking-settings"), &settings),
        ] {
            let mut body = body.clone();
            if let Some(featured) = sent {
                body["featured"] = json!(featured);
            }
            ok(call(&ctx, &s.c, "PUT", &path, Some(body)).await);
        }
        for path in ["/api/portal/offers", "/api/bookable-spaces?portal=true"] {
            let list = ok(call(&ctx, &pia, "GET", path, None).await);
            assert_eq!(list[0]["featured"], json!(shown), "{path} {sent:?}: {list}");
        }
        let read = ok(call(
            &ctx,
            &s.c,
            "GET",
            &format!("/api/spaces/{space}/booking-settings"),
            None,
        )
        .await);
        assert_eq!(read["featured"], json!(shown));
    }
}

#[laravel::test]
async fn registro_infortuni_con_allegati(app: laravel::Application) {
    let ctx = setup(&app).await;
    let s = school(&ctx, "pia.infortuni@example.org").await;
    let pia = account_for(&ctx, &s.c, &s.mom, "pia.infortuni@example.org").await;
    let lesson = lesson(&ctx, &s.offer, -60).await;
    let mut injury = json!({"person_id": s.ada, "occurred_on": "2026-03-02", "occurred_time": "18:30",
        "occurrence_id": lesson, "place": "Palestra", "description": "Distorsione alla caviglia",
        "claim_status": "to_report"});
    let made = id(&ok(call(
        &ctx,
        &s.c,
        "POST",
        "/api/injuries",
        Some(injury.clone()),
    )
    .await));
    let row = ok(call(&ctx, &s.c, "GET", &format!("/api/injuries/{made}"), None).await);
    assert_eq!(
        (row["offer_name"].as_str(), row["person_name"].as_str()),
        (Some("Pallavolo"), Some("Ada Grest")),
        "{row}"
    );

    for (key, value) in [
        ("occurred_on", json!("2999-01-01")),
        ("occurred_time", json!("25:99")),
        ("claim_status", json!("boh")),
        ("claimed_on", json!("2026-03-01")),
    ] {
        let mut bad = injury.clone();
        bad[key] = value;
        let r = call(&ctx, &s.c, "POST", "/api/injuries", Some(bad)).await;
        assert_eq!(
            r.body["error"]["code"], "injury.invalid",
            "{key}: {}",
            r.body
        );
    }
    injury["claim_status"] = json!("reported");
    injury["claimed_on"] = json!("2026-03-03");
    ok(call(
        &ctx,
        &s.c,
        "PUT",
        &format!("/api/injuries/{made}"),
        Some(injury),
    )
    .await);
    let reported = ok(call(
        &ctx,
        &s.c,
        "GET",
        "/api/injuries?claim_status=reported&q=caviglia",
        None,
    )
    .await);
    assert_eq!(reported.as_array().unwrap().len(), 1);
    assert_eq!(
        ok(call(
            &ctx,
            &s.c,
            "GET",
            "/api/injuries?claim_status=to_report",
            None
        )
        .await),
        json!([])
    );

    // il referto, cifrato, che se ne va con l'infortunio
    let file = crate::common::send_raw(
        &ctx.app,
        "POST",
        &ctx.a,
        &format!("/api/injuries/{made}/files?name=referto.pdf"),
        Some(&s.c),
        b"%PDF-1.4 referto".to_vec(),
    )
    .await;
    let file = id(&ok(file));
    assert!(
        call(
            &ctx,
            &s.c,
            "GET",
            &format!("/api/injury-files/{file}"),
            None
        )
        .await
        .status
        .is_success()
    );
    // dati sanitari: senza il permesso non si vede nulla, nemmeno la famiglia
    for path in [
        "/api/injuries".to_owned(),
        format!("/api/injury-files/{file}"),
    ] {
        assert_eq!(call(&ctx, &pia, "GET", &path, None).await.status, 403);
    }
    ok(call(&ctx, &s.c, "DELETE", &format!("/api/injuries/{made}"), None).await);
    assert_eq!(
        call(
            &ctx,
            &s.c,
            "GET",
            &format!("/api/injury-files/{file}"),
            None
        )
        .await
        .status,
        404
    );
}

#[laravel::test]
async fn presenza_dal_portale_col_qr(app: laravel::Application) {
    let ctx = setup(&app).await;
    let s = school(&ctx, "pia.qr@example.org").await;
    let pia = account_for(&ctx, &s.c, &s.mom, "pia.qr@example.org").await;
    let now = lesson(&ctx, &s.offer, 10).await;
    let later = lesson(&ctx, &s.offer, 240).await;
    // il QR c'è solo intorno alla lezione, e solo per chi la registra
    let early = call(
        &ctx,
        &s.c,
        "GET",
        &format!("/api/occurrences/{later}/checkin-code"),
        None,
    )
    .await;
    assert_eq!(
        early.body["error"]["code"], "occurrence.invalid",
        "{}",
        early.body
    );
    let path = format!("/api/occurrences/{now}/checkin-code");
    assert_eq!(call(&ctx, &pia, "GET", &path, None).await.status, 404);
    let qr = ok(call(&ctx, &s.c, "GET", &path, None).await);
    let code = qr["url"]
        .as_str()
        .unwrap()
        .split("codice=")
        .nth(1)
        .unwrap()
        .to_owned();
    assert!(qr["qr_svg"].as_str().unwrap().contains("<svg"));

    let seen = ok(call(
        &ctx,
        &pia,
        "GET",
        &format!("/api/portal/lesson-checkin?code={code}"),
        None,
    )
    .await);
    assert_eq!(seen["people"][0]["person_id"], s.ada.as_str(), "{seen}");
    assert_eq!(
        seen["people"].as_array().unwrap().len(),
        1,
        "la madre non è nell'elenco"
    );
    let check_in = |code: String, who: String| {
        let (ctx, pia) = (&ctx, &pia);
        async move {
            send(
                &ctx.app,
                "POST",
                &ctx.a,
                "/api/portal/lesson-checkin",
                Some(pia),
                Some(json!({"code": code, "person_ids": [who]})),
            )
            .await
        }
    };
    // un codice ritoccato, la madre che non è iscritta, il figlio di altri
    let forged = code.replacen(&now.replace('-', ""), &later.replace('-', ""), 1);
    assert_ne!(forged, code);
    assert_eq!(
        check_in(forged, s.ada.clone()).await.body["error"]["code"],
        "occurrence.invalid"
    );
    assert_eq!(
        check_in(code.clone(), s.mom.clone()).await.body["error"]["code"],
        "occurrence.invalid"
    );
    let other = person(&ctx, &s.c, "Zeno", "2015-01-01").await;
    assert!(!check_in(code.clone(), other).await.status.is_success());
    for _ in 0..2 {
        ok(check_in(code.clone(), s.ada.clone()).await);
    }
    let roster =
        async || ok(call(&ctx, &s.c, "GET", &format!("/api/occurrences/{now}"), None).await);
    let r = roster().await;
    assert_eq!(
        (
            r["roster"][0]["status"].as_str(),
            r["roster"][0]["checked_in"].as_bool()
        ),
        (Some("present"), Some(true)),
        "{r}"
    );
    assert_eq!(
        ok(call(&ctx, &s.c, "GET", &path, None).await)["checked_in"],
        1
    );
}

#[laravel::test]
async fn rasd_e_cruscotto(app: laravel::Application) {
    let ctx = setup(&app).await;
    let s = school(&ctx, "pia.rasd@example.org").await;
    let path = format!("/api/rasd/activities/{}", s.offer);
    let data = json!({"kind": "sport", "level": "provincial", "disciplines": "Pallavolo", "body": "CSI", "place": "Sona (VR)"});
    let mut bad = data.clone();
    bad["level"] = json!("alto");
    assert_eq!(
        call(&ctx, &s.c, "PUT", &path, Some(bad)).await.body["error"]["code"],
        "request.invalid"
    );
    ok(call(&ctx, &s.c, "PUT", &path, Some(data)).await);
    // il corso non ha una stagione: vale per le date
    for (from, to, found) in [
        ("2026-09-01", "2027-08-31", 1),
        ("2023-09-01", "2024-08-31", 0),
    ] {
        let season = id(&ok(call(
            &ctx,
            &s.c,
            "POST",
            "/api/seasons",
            Some(json!({"code": from, "starts_on": from, "ends_on": to, "status": "open"})),
        )
        .await));
        let rows = ok(call(
            &ctx,
            &s.c,
            "GET",
            &format!("/api/rasd?season_id={season}"),
            None,
        )
        .await);
        assert_eq!(
            rows["activities"].as_array().unwrap().len(),
            found,
            "{from}"
        );
    }
    let pending = ok(call(&ctx, &s.c, "GET", "/api/rasd?notified=false", None).await);
    let a = &pending["activities"][0];
    assert_eq!(
        (a["participants"].as_i64(), a["data"]["body"].as_str()),
        (Some(1), Some("CSI")),
        "{a}"
    );
    ok(call(
        &ctx,
        &s.c,
        "POST",
        "/api/rasd/notices",
        Some(json!({"kind": "activities", "ids": [s.offer], "notified_on": "2026-12-01"})),
    )
    .await);
    assert_eq!(
        ok(call(&ctx, &s.c, "GET", "/api/rasd?notified=false", None).await)["activities"],
        json!([])
    );
    for list in ["rasd_cards", "rasd_activities", "rasd_workers", "injuries"] {
        let r = call(
            &ctx,
            &s.c,
            "GET",
            &format!("/api/lists/{list}/file?format=csv"),
            None,
        )
        .await;
        assert!(r.status.is_success(), "{list}: {} {}", r.status, r.body);
    }

    // i riquadri si calcolano solo se scelti
    let lesson: Uuid = lesson(&ctx, &s.offer, -120).await.parse().unwrap();
    let ada: Uuid = s.ada.parse().unwrap();
    tenancy::run(ctx.tenant(&ctx.a).await, async || {
        sql::query(
            "insert into attendance (occurrence_id, person_id, status) values ($1, $2, 'present')",
        )
        .bind(lesson)
        .bind(ada)
        .exec()
        .await
    })
    .await
    .unwrap();
    let home = ok(call(&ctx, &s.c, "GET", "/api/home", None).await);
    assert_eq!(
        home["members"]["months"].as_array().unwrap().len(),
        12,
        "{home}"
    );
    assert_eq!(home["revenue"]["months"].as_array().unwrap().len(), 12);
    assert_eq!(
        (
            home["top_offers"][0]["name"].as_str(),
            home["top_offers"][0]["presences"].as_i64()
        ),
        (Some("Pallavolo"), Some(1)),
        "{home}"
    );
    assert_eq!(home["enrolled_by_section"][0]["count"], 1);
    assert_eq!(home["deadlines"]["overdue_count"], 0);
    ok(call(
        &ctx,
        &s.c,
        "PUT",
        "/api/home/layout",
        Some(json!({"widgets": ["revenue"]})),
    )
    .await);
    let home = ok(call(&ctx, &s.c, "GET", "/api/home", None).await);
    assert!(
        home["members"].is_null() && !home["revenue"].is_null(),
        "{home}"
    );
}

/// Un avviso formattato: ripulito nello storico, formattato nell'email e nel centro notifiche, e
/// leggibile anche nel testo semplice che parte accanto all'HTML.
#[laravel::test]
async fn avviso_formattato_per_email(app: laravel::Application) {
    let ctx = setup(&app).await;
    let s = school(&ctx, "pia.formati@example.org").await;
    let leo = person(&ctx, &s.c, "Leo", "2017-01-01").await;
    ok(call(&ctx, &s.c, "POST", "/api/guardianships", Some(json!({"guardian_id": s.mom, "ward_id": leo, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    ok(call(
        &ctx,
        &s.c,
        "POST",
        &format!("/api/offers/{}/enrollments", s.offer),
        Some(json!({"person_id": leo})),
    )
    .await);
    let pia = account_for(&ctx, &s.c, &s.mom, "pia.formati@example.org").await;
    let mut notice = json!({"title": "Gita", "audience_kind": "offer", "audience_id": s.offer,
        "body": "<p>Si parte <strong>alle 8</strong>.<script>alert(1)</script></p><ul><li><p>pranzo</p></li></ul>"});
    let made = id(&ok(call(
        &ctx,
        &s.c,
        "POST",
        "/api/announcements",
        Some(notice.clone()),
    )
    .await));
    let clean = "<p>Si parte <strong>alle 8</strong>.</p><ul><li><p>pranzo</p></li></ul>";
    let seen = ok(call(&ctx, &pia, "GET", "/api/portal/announcements", None).await);
    assert_eq!(
        (seen[0]["body"].as_str(), seen[0]["excerpt"].as_str()),
        (Some(clean), Some("Si parte alle 8. - pranzo")),
        "{seen}"
    );
    let center = ok(call(&ctx, &pia, "GET", "/api/notifications", None).await);
    let item = center["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["template"] == "announcement")
        .unwrap();
    assert_eq!(item["html"], clean);
    let text = item["body"].as_str().unwrap();
    assert!(
        text.contains("Si parte alle 8.\n\n- pranzo") && !text.contains('<'),
        "{text}"
    );

    let html = tenancy::run(
        ctx.tenant(&ctx.a).await,
        async || -> laravel::Result<String> {
            let payload: Value =
                sql::query("select payload from message where template = 'announcement'")
                    .scalar_one()
                    .await?;
            Ok(
                app::actions::sent_emails::preview("announcement", "it", &payload)
                    .await
                    .unwrap(),
            )
        },
    )
    .await
    .unwrap();
    assert!(html.contains("<strong>alle 8</strong>"), "{html}");
    assert!(
        !html.contains("testo-formattato") && !html.contains("&lt;p"),
        "{html}"
    );

    // già partito: il testo com'era passa, uno diverso no
    let path = format!("/api/announcements/{made}");
    notice["featured"] = json!(true);
    let same = call(&ctx, &s.c, "PUT", &path, Some(notice.clone())).await;
    assert_eq!(same.status, 204, "{}", same.body);
    notice["body"] = json!("<p>Si parte alle 9.</p>");
    let other = call(&ctx, &s.c, "PUT", &path, Some(notice)).await;
    assert_eq!(other.body["error"]["code"], "announcement.invalid");
}

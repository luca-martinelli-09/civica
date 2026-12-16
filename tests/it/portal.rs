//! Portale delle famiglie: la mamma vede sé e il figlio, paga online le sue rate e scarica le
//! ricevute; chi sta fuori dalla famiglia non esiste, e il back-office resta chiuso.

use crate::common::{login, send, setup};
use crate::offers::{call, ok, person, structure};
use app::models::{Consent, Enrollment};
use app::tenancy;
use serde_json::{Value, json};

/// Invita la persona, accetta l'invito dall'email e restituisce il cookie della sua sessione.
pub(crate) async fn account_for(
    ctx: &crate::common::Ctx,
    c: &str,
    person: &str,
    email: &str,
) -> String {
    ok(call(
        ctx,
        c,
        "POST",
        "/api/accounts/invitations",
        Some(json!({"person_id": person})),
    )
    .await);
    let (_, payload) = crate::access::last_message(ctx, &ctx.a, email)
        .await
        .unwrap();
    let token = payload["secret_link"]
        .as_str()
        .unwrap()
        .split("token=")
        .nth(1)
        .unwrap();
    send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/auth/invitation/acceptance",
        None,
        Some(json!({"token": token, "password": "password-della-persona"})),
    )
    .await
    .session_cookie
    .unwrap()
}

#[laravel::test]
async fn la_famiglia_nel_portale(app: laravel::Application) {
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
        Some(json!({"code": "minibasket", "name": "Minibasket",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(json!([{"code": "quota", "label": "Quota",
        "amount_cents": 6000, "revenue_nature": "specific_consideration"}])),
    )
    .await);
    let mom = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Marta", "last_name": "Bassi",
        "birth_date": "1984-05-05", "email": "marta.bassi@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kid = person(&ctx, &c, "Teo", "2016-01-01").await;
    let stranger = person(&ctx, &c, "Ugo", "2016-01-01").await;
    ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mom, "ward_id": kid, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    for p in [&kid, &stranger] {
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": p})),
        )
        .await);
    }
    let rate = |p: &str| {
        let path = format!("/api/persons/{p}/charges");
        let (ctx, c) = (&ctx, c.clone());
        async move { ok(call(ctx, &c, "GET", &path, None).await)[0]["installments"][0]["id"].clone() }
    };
    let kid_rate = rate(&kid).await;
    let stranger_rate = rate(&stranger).await;
    let receipt = |payer: &str, installment: Value| {
        let body = json!({"payer_person_id": payer, "method": "cash", "amount_cents": 1000,
                          "received_on": "2026-11-02", "installment_ids": [installment]});
        let (ctx, c) = (&ctx, c.clone());
        async move {
            ok(call(ctx, &c, "POST", "/api/payments", Some(body)).await)["receipt"]["id"].clone()
        }
    };
    let ours = receipt(&mom, kid_rate.clone()).await;
    let theirs = receipt(&stranger, stranger_rate.clone()).await;

    // la mamma accetta l'invito ed entra
    let marta = account_for(&ctx, &c, &mom, "marta.bassi@example.org").await;
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let get = |path: String| {
        let (ctx, marta) = (&ctx, marta.clone());
        async move { send(&ctx.app, "GET", &ctx.a, &path, Some(&marta), None).await }
    };

    let family = get("/api/portal/family".into()).await.body;
    let relations: Vec<(&str, &str)> = family
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["first_name"].as_str().unwrap(),
                p["relation"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(relations, [("Marta", "self"), ("Teo", "ward")]);
    let detail = get(format!("/api/portal/people/{kid}")).await.body;
    assert_eq!(detail["charges"][0]["list_amount_cents"], 6000);
    assert_eq!(detail["enrollments"][0]["offer_name"], "Minibasket");
    assert_eq!(
        detail["enrollments"][0]["offer_id"],
        detail["charges"][0]["offer_id"]
    );
    assert!(detail["payments"][0]["receipt_number"].is_string());
    assert_eq!(
        get(format!("/api/portal/people/{stranger}")).await.status,
        404,
        "fuori dalla famiglia"
    );
    // la ricevuta della famiglia si apre (senza servizio PDF risponde 503), quella degli altri no
    assert_ne!(
        get(format!(
            "/api/portal/documents/{}/pdf",
            ours.as_str().unwrap()
        ))
        .await
        .status,
        404
    );
    assert_eq!(
        get(format!(
            "/api/portal/documents/{}/pdf",
            theirs.as_str().unwrap()
        ))
        .await
        .status,
        404
    );
    assert_eq!(
        get("/api/portal/tax-summary?year=2026".into()).await.status,
        200
    );

    // le foto: la mamma carica quella del figlio e la propria, la segreteria le vede
    {
        use crate::projects::{PNG, image_call};
        let kid_photo = format!("/api/portal/people/{kid}/photo");
        let own_photo = format!("/api/portal/people/{mom}/photo");
        let alien = format!("/api/portal/people/{stranger}/photo");
        assert_eq!(
            image_call(&ctx, &marta, "GET", &kid_photo, b"").await.0,
            404
        );
        for p in [&kid_photo, &own_photo] {
            assert_eq!(image_call(&ctx, &marta, "PUT", p, PNG).await.0, 204);
        }
        for m in ["PUT", "GET", "DELETE"] {
            assert_eq!(image_call(&ctx, &marta, m, &alien, PNG).await.0, 404, "{m}");
        }
        let (st, _, body) = image_call(&ctx, &marta, "GET", &kid_photo, b"").await;
        assert_eq!((st, body.as_slice()), (axum::http::StatusCode::OK, PNG));
        let family = get("/api/portal/family".into()).await.body;
        for p in family.as_array().unwrap() {
            let url = p["photo_url"].as_str().unwrap();
            let id = p["id"].as_str().unwrap();
            assert!(
                url.starts_with(&format!("/api/portal/people/{id}/photo?v=")),
                "{url}"
            );
        }
        let detail = get(format!("/api/portal/people/{kid}")).await.body;
        assert!(detail["person"]["photo_url"].is_string(), "{detail}");
        let office = call(&ctx, &c, "GET", &format!("/api/persons/{kid}"), None).await;
        assert!(
            office.body["photo_url"]
                .as_str()
                .unwrap()
                .starts_with(&format!("/api/persons/{kid}/photo?v="))
        );
        assert_eq!(
            image_call(&ctx, &c, "GET", &format!("/api/persons/{kid}/photo"), b"")
                .await
                .0,
            200
        );
        assert_eq!(
            image_call(&ctx, &marta, "DELETE", &kid_photo, b"").await.0,
            204
        );
        assert_eq!(
            image_call(&ctx, &marta, "GET", &kid_photo, b"").await.0,
            404
        );
    }

    let pay = |installment: Value| {
        let (ctx, marta) = (&ctx, marta.clone());
        async move {
            send(
                &ctx.app,
                "POST",
                &ctx.a,
                "/api/portal/pay",
                Some(&marta),
                Some(json!({"installment_ids": [installment]})),
            )
            .await
        }
    };
    let checkout = pay(kid_rate.clone()).await;
    assert_eq!(checkout.status, 201, "{}", checkout.body);
    assert_eq!(checkout.body["amount_cents"], 5000, "il residuo della rata");
    // si torna ai pagamenti del portale, o alla pagina chiesta se è del portale: mai fuori
    assert!(
        checkout.body["checkout_url"]
            .as_str()
            .unwrap()
            .ends_with("?back=/portale/pagamenti"),
        "{}",
        checkout.body
    );
    for (to, status) in [
        ("/portale/prenotazioni/abc-1", 201),
        ("https://altro.example/portale", 400),
        ("//altro.example/portale", 400),
        ("/accesso", 400),
        ("/portale/../accesso", 400),
    ] {
        let r = send(
            &ctx.app,
            "POST",
            &ctx.a,
            "/api/portal/pay",
            Some(&marta),
            Some(json!({"installment_ids": [kid_rate], "return_to": to})),
        )
        .await;
        assert_eq!(r.status, status, "{to}: {}", r.body);
    }
    assert_eq!(pay(stranger_rate).await.status, 404);
    // il back-office resta chiuso
    assert_eq!(get(format!("/api/persons/{kid}/charges")).await.status, 403);

    // il certificato medico del figlio lo registra la mamma, la segreteria lo verifica
    let certificate = ok(call(&ctx, &c, "POST", "/api/document-types", Some(json!({"code": "certificato-medico",
        "name": "Certificato medico", "has_expiry": true, "privacy_class": "special", "reminder_days": [30],
        "active": true}))).await)["id"].clone();
    let add = |who: &str, body: Value| {
        let (ctx, marta, path) = (
            &ctx,
            marta.clone(),
            format!("/api/portal/people/{who}/documents"),
        );
        async move { send(&ctx.app, "POST", &ctx.a, &path, Some(&marta), Some(body)).await }
    };
    let doc = json!({"document_type_id": certificate, "issued_on": "2026-10-01", "expires_on": "2027-09-30"});
    assert_eq!(
        add(&kid, json!({"document_type_id": certificate}))
            .await
            .body["error"]["code"],
        "document.expiry_required"
    );
    assert_eq!(add(&kid, doc.clone()).await.status, 201);
    assert_eq!(add(&stranger, doc).await.status, 404);
    let docs = get(format!("/api/portal/people/{kid}/documents"))
        .await
        .body;
    assert_eq!(
        (
            docs["documents"][0]["status"].clone(),
            docs["documents"][0]["light"].clone()
        ),
        (json!("uploaded"), json!("ok"))
    );
    assert_eq!(docs["types"][0]["name"], "Certificato medico");

    // iscrizione online di più persone della famiglia, firmata dalla mamma
    let coro = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "coro", "name": "Coro",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .clone();
    let offers = get("/api/portal/offers".into()).await.body;
    assert!(
        offers
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["name"] == "Coro")
    );
    // le voci del riepilogo sommano al prezzo di partenza
    for o in offers.as_array().unwrap() {
        let sum: i64 = o["prices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["amount_cents"].as_i64().unwrap())
            .sum();
        assert_eq!(o["base_cents"].as_i64(), Some(sum));
    }
    // l'informativa privacy dell'entità va accettata per iscriversi
    let entity = crate::common::section_entity(tenant, &unit).await;
    let privacy = ok(call(&ctx, &c, "POST", "/api/notices", Some(json!({"legal_entity_id": entity, "kind": "privacy",
        "version": "2026", "locale": "it", "title": "Informativa privacy", "body": "Trattiamo i dati per le iscrizioni.",
        "guardian_signature_rule": "one"}))).await)["id"].as_str().unwrap().to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/notices/{privacy}/publication"),
        None,
    )
    .await);
    let notices = get(format!(
        "/api/portal/offers/{}/notices",
        coro.as_str().unwrap()
    ))
    .await
    .body;
    assert_eq!(notices[0]["id"], privacy.as_str());
    let refused = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/portal/enroll",
        Some(&marta),
        Some(json!({"person_id": kid, "offer_id": coro})),
    )
    .await;
    assert_eq!(
        refused.body["error"]["code"], "enrollment.choices_invalid",
        "senza l'informativa accettata"
    );
    let enroll = |who: &str, offer: &Value| {
        let body = json!({"person_id": who, "offer_id": offer, "consents": [{"notice_id": privacy, "granted": true}]});
        let (ctx, marta) = (&ctx, marta.clone());
        async move {
            send(
                &ctx.app,
                "POST",
                &ctx.a,
                "/api/portal/enroll",
                Some(&marta),
                Some(body),
            )
            .await
        }
    };
    let teo = enroll(&kid, &coro).await;
    assert_eq!(teo.status, 201, "{}", teo.body);
    assert_eq!(enroll(&mom, &coro).await.status, 201);
    assert_eq!(enroll(&stranger, &coro).await.status, 404);
    assert_eq!(
        enroll(&kid, &json!(offer)).await.status,
        409,
        "già iscritto"
    );
    let enrollment = teo.body["id"]
        .as_str()
        .unwrap()
        .parse::<uuid::Uuid>()
        .unwrap();
    let kid_id = kid.parse::<uuid::Uuid>().unwrap();
    let (channel, consent) = tenancy::run(tenant, async || {
        let channel = Enrollment::find_or_fail(enrollment).await?.channel;
        let consent = Consent::query()
            .filter(Consent::person_id.eq(kid_id))
            .first_or_fail()
            .await?;
        Ok::<_, laravel::Error>((channel, consent))
    })
    .await
    .unwrap();
    assert_eq!(channel, "online");
    let (by, via) = (consent.given_by_person_id, consent.channel);
    assert_eq!(
        (by.map(|b| b.to_string()), via.as_str()),
        (Some(mom.clone()), "online"),
        "consenso dato online dalla mamma"
    );
}

#[laravel::test]
async fn tessera_digitale_con_verifica(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let entity = crate::common::section_entity(tenant, &unit).await;
    let kind = ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "rollover_day": "10-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": "board_resolution"}))).await)["id"].clone();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/legal-entities/{entity}/membership-status-rules"),
        Some(json!({"rules": crate::members::rules(0), "preview": false})),
    )
    .await);
    let marta = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Marta", "last_name": "Bassi",
        "email": "marta.socia@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let today = app::tenancy::today_offline();
    let member = ok(call(&ctx, &c, "POST", "/api/memberships", Some(json!({"legal_entity_id": entity, "party_id": marta,
        "membership_type_id": kind, "category": "ordinario", "admitted_on": today - chrono::Duration::days(30),
        "admission_ref": "Delibera 1/2026"}))).await)
        ["id"].as_str().unwrap().to_owned();

    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/accounts/invitations",
        Some(json!({"person_id": marta})),
    )
    .await);
    let (_, payload) = crate::access::last_message(&ctx, &ctx.a, "marta.socia@example.org")
        .await
        .unwrap();
    let token = payload["secret_link"]
        .as_str()
        .unwrap()
        .split("token=")
        .nth(1)
        .unwrap();
    let session = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/auth/invitation/acceptance",
        None,
        Some(json!({"token": token, "password": "password-di-marta"})),
    )
    .await
    .session_cookie
    .unwrap();
    let cards = |s: String| {
        let (ctx, marta) = (&ctx, marta.clone());
        async move {
            send(
                &ctx.app,
                "GET",
                &ctx.a,
                &format!("/api/portal/people/{marta}/cards"),
                Some(&s),
                None,
            )
            .await
            .body
        }
    };
    let check = |code: String| {
        let ctx = &ctx;
        async move {
            send(
                &ctx.app,
                "GET",
                &ctx.a,
                &format!("/api/public/cards/{code}"),
                None,
                None,
            )
            .await
        }
    };

    // senza quota pagata la tessera non vale
    let card = cards(session.clone()).await[0].clone();
    assert!(card["qr_svg"].as_str().unwrap().contains("<svg"));
    // la tessera a schermo è quella del modello dell'ente, nel formato carta di credito
    let page = card["page"]["html"].as_str().unwrap();
    assert!(
        page.contains("Marta Bassi") && page.contains("<svg"),
        "{page}"
    );
    assert_eq!(
        (
            card["page"]["width"].clone(),
            card["page"]["height"].clone()
        ),
        (json!(324), json!(204))
    );
    let code = card["code"].as_str().unwrap().to_owned();
    let before = check(code.clone()).await.body;
    assert_eq!(
        (before["valid"].clone(), before["holder"].clone()),
        (json!(false), json!("Marta B."))
    );
    // pagata la quota, lo stato è in regola e la tessera vale; il codice resta lo stesso
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/memberships/{member}/periods"),
        Some(json!({"paid_on": today})),
    )
    .await);
    let session2 = session.clone();
    assert_eq!(cards(session).await[0]["code"], code);
    assert_eq!(check(code.clone()).await.body["valid"], true);
    assert_eq!(check("NONESISTE".into()).await.status, 404);
    // la tessera per la stampa: senza servizio PDF nei test risponde 503, mai 404
    let pdf = |c: String| {
        let (ctx, marta, s) = (&ctx, marta.clone(), session2.clone());
        async move {
            send(
                &ctx.app,
                "GET",
                &ctx.a,
                &format!("/api/portal/people/{marta}/cards/{c}/pdf"),
                Some(&s),
                None,
            )
            .await
            .status
        }
    };
    assert_ne!(pdf(code.clone()).await, 404);
    assert_eq!(pdf("NONESISTE".into()).await, 404);
}

#[laravel::test]
async fn attivita_pubbliche_e_calendario(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    for (code, status) in [("estate", "published"), ("bozza", "draft")] {
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/offers",
            Some(json!({"code": code, "name": format!("Campo, {code}"),
            "offer_type_id": kind, "section_id": unit, "status": status,
            "starts_on": "2027-06-15", "ends_on": "2027-06-30"})),
        )
        .await);
    }
    let list = send(&ctx.app, "GET", &ctx.a, "/api/public/offers", None, None).await;
    assert_eq!(list.status, 200);
    let names: Vec<&str> = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Campo, estate"], "le bozze non si vedono");
    let ics = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/public/offers.ics",
        None,
        None,
    )
    .await;
    let text = String::from_utf8(ics.raw).unwrap();
    assert!(text.starts_with("BEGIN:VCALENDAR\r\n"), "{text}");
    assert!(text.contains("SUMMARY:Campo\\, estate\r\n"), "{text}");
    assert!(
        text.contains("DTSTART;VALUE=DATE:20270615\r\nDTEND;VALUE=DATE:20270701\r\n"),
        "{text}"
    );
}

#[laravel::test]
async fn siti_autorizzati_per_i_widget(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let bad = call(
        &ctx,
        &c,
        "PUT",
        "/api/widget-origins",
        Some(json!({"origins": ["https://banda.it/pagina"]})),
    )
    .await;
    assert_eq!(bad.status, 400);
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/widget-origins",
        Some(
            json!({"origins": ["https://Banda.it/", "https://banda.it", "http://localhost:8099"]}),
        ),
    )
    .await);
    let public = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/public/widget-origins",
        None,
        None,
    )
    .await
    .body;
    assert_eq!(
        public["origins"],
        json!(["http://localhost:8099", "https://banda.it"])
    );
    // l'altro ente non li vede
    let other = send(
        &ctx.app,
        "GET",
        &ctx.b,
        "/api/public/widget-origins",
        None,
        None,
    )
    .await
    .body;
    assert_eq!(other["origins"], json!([]));
}

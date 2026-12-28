//! I documenti di più record in un solo PDF: ordine e pagine, chi si salta e perché, permessi,
//! isolamento fra enti e account, limite, e niente che cambi nei dati, tranne il codice delle tessere.

use crate::common::{Ctx, login, send, setup};
use crate::invoices::{issuer, lines};
use crate::offers::{call, ok, person};
use app::actions::document_bundles;
use app::models::{DocumentBundle, Membership};
use app::sql::Fetch as _;
use app::tenancy;
use laravel::db::{self, values};
use serde_json::{Value, json};
use uuid::Uuid;

/// La larghezza di ogni pagina, in punti: le tessere sono più strette dei fogli A4.
fn widths(pdf: &[u8]) -> Vec<u32> {
    String::from_utf8_lossy(pdf)
        .split("/MediaBox")
        .skip(1)
        .map(|s| {
            let inner = s.split(['[', ']']).nth(1).unwrap();
            let width = inner.split_whitespace().nth(2).unwrap();
            width.parse::<f64>().unwrap().round() as u32
        })
        .collect()
}

async fn ask(ctx: &Ctx, c: &str, items: &[(&str, &Value)]) -> crate::common::Resp {
    let items: Vec<Value> = items
        .iter()
        .map(|(kind, id)| json!({"kind": kind, "id": id}))
        .collect();
    call(
        ctx,
        c,
        "POST",
        "/api/document-bundles",
        Some(json!({"items": items})),
    )
    .await
}

/// Chiede la stampa, fa il lavoro del job e restituisce l'indirizzo e lo stato.
async fn printed(ctx: &Ctx, c: &str, items: &[(&str, &Value)]) -> (String, Value) {
    let id = ok(ask(ctx, c, items).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let path = format!("/api/document-bundles/{id}");
    let queued = ok(call(ctx, c, "GET", &path, None).await);
    assert_eq!(queued["status"], "queued");
    assert_eq!(queued["ready"], false);
    document_bundles::build(
        ctx.tenant(&ctx.a).await,
        id.parse().unwrap(),
        "http://a.localhost",
    )
    .await
    .unwrap();
    let done = ok(call(ctx, c, "GET", &path, None).await);
    (path, done)
}

/// Le tabelle che una stampa non deve toccare: documenti emessi, messaggi, stati dei record.
async fn untouched(tenant: Uuid) -> String {
    tenancy::run(tenant, async || {
        // SQL: un'impronta di più tabelle insieme
        app::sql::query(
            "select jsonb_build_array(
                (select jsonb_agg(to_jsonb(d) order by d.id) from fiscal_document d),
                (select jsonb_agg(to_jsonb(e) order by e.id) from estimate e),
                (select count(*) from issued_document),
                (select count(*) from message),
                (select jsonb_agg(to_jsonb(m) - 'card_code' order by m.id) from membership m),
                (select jsonb_agg(to_jsonb(g) order by g.id) from engagement g),
                (select jsonb_agg(to_jsonb(r) order by r.id) from document_request r),
                (select jsonb_agg(to_jsonb(b) order by b.id) from asset b),
                (select jsonb_agg(to_jsonb(l) order by l.id) from asset_loan l))::text",
        )
        .scalar_one::<String>()
        .await
    })
    .await
    .unwrap()
}

/// I codici delle tessere, in ordine di numero di socio.
async fn codes(tenant: Uuid) -> Vec<Option<String>> {
    tenancy::run(tenant, async || {
        Membership::query()
            .order_by(Membership::member_number.asc())
            .pluck(Membership::card_code)
            .await
    })
    .await
    .unwrap()
}

#[laravel::test]
async fn un_solo_pdf_in_ordine_e_senza_toccare_niente(app: laravel::Application) {
    let ctx = setup(&app).await;
    let tenant = ctx.tenant(&ctx.a).await;
    let (c, entity, bar) = issuer(&ctx).await;
    let post = |path: &'static str, body: Value| {
        let (ctx, c) = (&ctx, c.clone());
        async move { ok(call(ctx, &c, "POST", path, Some(body)).await) }
    };
    let invoice = post(
        "/api/invoices",
        json!({"legal_entity_id": entity, "party_id": bar, "issued_on": "2026-03-10", "lines": lines()}),
    )
    .await["id"]
        .clone();
    let draft = post(
        "/api/invoice-drafts",
        json!({"legal_entity_id": entity, "party_id": bar, "lines": lines()}),
    )
    .await["id"]
        .clone();
    let estimate = post(
        "/api/estimates",
        json!({"legal_entity_id": entity, "party_id": bar, "issued_on": "2026-04-01", "lines": lines()}),
    )
    .await["id"]
        .clone();

    // tre soci: uno con la tessera aperta, uno che non l'ha mai aperta, uno cessato
    let kind = post(
        "/api/membership-types",
        json!({"legal_entity_id": entity, "code": "socio", "name": "Socio", "period_kind": "fixed",
            "duration_months": 12, "fixed_start": "01-01", "admission_mode": "delegated"}),
    )
    .await["id"]
        .clone();
    let mut members = vec![];
    for name in ["Eva", "Ivo", "Ugo"] {
        let p = person(&ctx, &c, name, "1980-01-01").await;
        members.push(
            post(
                "/api/memberships",
                json!({"legal_entity_id": entity, "party_id": p, "membership_type_id": kind,
                    "category": "ordinario", "admitted_on": "2020-01-01"}),
            )
            .await["id"]
                .clone(),
        );
    }
    let eva: Uuid = members[0].as_str().unwrap().parse().unwrap();
    let ugo: Uuid = members[2].as_str().unwrap().parse().unwrap();
    let code = format!("t{}", Uuid::new_v4().simple());
    tenancy::run(tenant, async || {
        Membership::query()
            .filter(Membership::id.eq(eva))
            .update_values(values! { card_code: code.as_str() })
            .await?;
        Membership::query()
            .filter(Membership::id.eq(ugo))
            .update_values(
                values! { ended_on: db::raw!("date '2026-06-30'"), end_reason: "resigned" },
            )
            .await
    })
    .await
    .unwrap();

    let before = untouched(tenant).await;
    let unknown = json!(Uuid::new_v4());
    let (path, done) = printed(
        &ctx,
        &c,
        &[
            ("membership", &members[0]),
            ("fiscal_document", &invoice),
            ("membership", &members[2]),
            ("estimate", &estimate),
            ("membership", &members[0]),
            ("invoice_draft", &draft),
            ("estimate", &unknown),
        ],
    )
    .await;
    assert_eq!(done["status"], "done", "{done}");
    assert_eq!(
        (&done["total"], &done["processed"]),
        (&json!(6), &json!(6)),
        "il doppione conta una volta"
    );
    assert_eq!(
        done["skipped"],
        json!([{"id": members[2], "reason": "bundle.no_card"}, {"id": unknown, "reason": "not_found"}])
    );
    let file = call(&ctx, &c, "GET", &format!("{path}/file"), None).await;
    assert_eq!(file.status, 200);
    assert!(file.raw.starts_with(b"%PDF"));
    let pages = widths(&file.raw);
    assert_eq!(pages.len(), 4, "{pages:?}");
    assert!(
        pages[0] < 300 && pages[1..].iter().all(|w| *w > 500),
        "la tessera è la prima, come nell'elenco: {pages:?}"
    );
    let (path, _) = printed(
        &ctx,
        &c,
        &[
            ("estimate", &estimate),
            ("fiscal_document", &invoice),
            ("membership", &members[0]),
        ],
    )
    .await;
    let file = call(&ctx, &c, "GET", &format!("{path}/file"), None).await;
    let pages = widths(&file.raw);
    assert!(pages.len() == 3 && pages[2] < 300, "{pages:?}");

    // chi non ha mai aperto la tessera la riceve adesso, una volta sola anche con due stampe insieme
    assert_eq!(codes(tenant).await, [Some(code.clone()), None, None]);
    let ivo = [("membership", &members[1]), ("membership", &members[0])];
    let ivo_back = [ivo[1], ivo[0]];
    let (first, second) = tokio::join!(printed(&ctx, &c, &ivo), printed(&ctx, &c, &ivo_back));
    let given = codes(tenant).await;
    assert_eq!((&given[0], &given[2]), (&Some(code), &None));
    assert!(given[1].is_some());
    for (path, done) in [first, second] {
        assert_eq!(done["skipped"], json!([]));
        let file = call(&ctx, &c, "GET", &format!("{path}/file"), None).await;
        assert_eq!(widths(&file.raw).len(), 2);
    }
    printed(&ctx, &c, &ivo).await;
    assert_eq!(codes(tenant).await, given, "il codice non cambia più");

    assert_eq!(untouched(tenant).await, before, "niente emesso né cambiato");

    // nessuno ha un documento: finisce bene, senza file
    let (path, none) = printed(&ctx, &c, &[("membership", &members[2])]).await;
    assert_eq!(
        (&none["status"], &none["ready"]),
        (&json!("done"), &json!(false))
    );
    let file = call(&ctx, &c, "GET", &format!("{path}/file"), None).await;
    assert_eq!(file.status, 404);
}

#[laravel::test]
async fn riepiloghi_e_ricevute(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/installment-plans",
        Some(json!({"code": "unica", "name": "Unica",
        "lines": [{"share_bp": 10000, "due_rule": {"kind": "fixed", "date": "2027-01-31"}}]})),
    )
    .await);
    let (unit, kind) = crate::offers::structure(&ctx, &c).await;
    let mut enrollments = vec![];
    for (code, price) in [("flauto", true), ("coro", false)] {
        let offer = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/offers",
            Some(
                json!({"code": code, "name": code, "offer_type_id": kind, "section_id": unit,
                "status": "published"}),
            ),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        if price {
            ok(call(
                &ctx,
                &c,
                "PUT",
                &format!("/api/offers/{offer}/prices"),
                Some(json!([
                {"code": "corso", "label": "Corso", "amount_cents": 30000,
                 "revenue_nature": "specific_consideration", "installment_plan": "unica"}])),
            )
            .await);
        }
        let p = person(&ctx, &c, code, "1990-01-01").await;
        let e = ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": p, "notify": false})),
        )
        .await)["id"]
            .clone();
        enrollments.push((p, e));
    }
    let (payer, paid) = &enrollments[0];
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{payer}/charges"),
        None,
    )
    .await);
    let mut payments = vec![];
    for receipt in [true, false] {
        payments.push(
            ok(call(&ctx, &c, "POST", "/api/payments", Some(json!({"payer_person_id": payer,
                "method": "cash", "amount_cents": 1000, "received_on": tenancy::today_offline(),
                "installment_ids": [charges[0]["installments"][0]["id"]], "issue_receipt": receipt}))).await)["id"]
            .clone(),
        );
    }
    // nessun riepilogo è mai stato generato: esce lo stesso, senza lasciare un documento emesso
    let issued = tenancy::run(ctx.tenant(&ctx.a).await, async || {
        app::models::IssuedDocument::query().count().await
    })
    .await
    .unwrap();
    assert_eq!(issued, 0);
    let before = untouched(ctx.tenant(&ctx.a).await).await;
    let (path, done) = printed(
        &ctx,
        &c,
        &[
            ("enrollment", paid),
            ("enrollment", &enrollments[1].1),
            ("payment", &payments[0]),
            ("payment", &payments[1]),
        ],
    )
    .await;
    assert_eq!(
        done["skipped"],
        json!([{"id": enrollments[1].1, "reason": "bundle.no_installments"},
               {"id": payments[1], "reason": "bundle.no_receipt"}])
    );
    let file = call(&ctx, &c, "GET", &format!("{path}/file"), None).await;
    assert_eq!(widths(&file.raw).len(), 2);
    assert_eq!(untouched(ctx.tenant(&ctx.a).await).await, before);
}

#[laravel::test]
async fn permessi_enti_e_limiti(app: laravel::Application) {
    let ctx = setup(&app).await;
    let tenant = ctx.tenant(&ctx.a).await;
    let (c, entity, bar) = issuer(&ctx).await;
    let estimate = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/estimates",
        Some(json!({"legal_entity_id": entity, "party_id": bar, "issued_on": "2026-04-01", "lines": lines()})),
    )
    .await)["id"]
        .clone();

    // l'altro ente: il record non esiste, e la stampa di questo non si vede
    let b = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let other = ok(send(
        &ctx.app,
        "POST",
        &ctx.b,
        "/api/document-bundles",
        Some(&b),
        Some(json!({"items": [{"kind": "estimate", "id": estimate}]})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    document_bundles::build(
        ctx.tenant(&ctx.b).await,
        other.parse().unwrap(),
        "http://b.localhost",
    )
    .await
    .unwrap();
    let theirs = format!("/api/document-bundles/{other}");
    let seen = ok(send(&ctx.app, "GET", &ctx.b, &theirs, Some(&b), None).await);
    assert_eq!(
        seen["skipped"],
        json!([{"id": estimate, "reason": "not_found"}])
    );
    assert_eq!(seen["ready"], false);
    assert_eq!(call(&ctx, &c, "GET", &theirs, None).await.status, 404);

    // gli stessi permessi del documento da solo: il riepilogo lo fa chi scrive le iscrizioni; e
    // nessuno vede le stampe altrui
    let (path, _) = printed(&ctx, &c, &[("estimate", &estimate)]).await;
    let reader = crate::booking_payments::reader(&ctx, &c).await;
    let denied = ask(
        &ctx,
        &reader,
        &[("estimate", &estimate), ("enrollment", &estimate)],
    )
    .await;
    assert_eq!(denied.status, 403, "{}", denied.body);
    for p in [path.clone(), format!("{path}/file")] {
        assert_eq!(call(&ctx, &reader, "GET", &p, None).await.status, 404);
    }
    assert_eq!(
        send(&ctx.app, "GET", &ctx.a, &path, None, None)
            .await
            .status,
        401
    );

    // niente e troppi
    let empty = ask(&ctx, &c, &[]).await;
    assert_eq!(
        (empty.status.as_u16(), &empty.body["error"]["code"]),
        (400, &json!("bulk.target_empty"))
    );
    let many: Vec<Value> = (0..501).map(|_| json!(Uuid::new_v4())).collect();
    let many: Vec<(&str, &Value)> = many.iter().map(|id| ("estimate", id)).collect();
    let too_many = ask(&ctx, &c, &many).await;
    assert_eq!(
        (too_many.status.as_u16(), &too_many.body["error"]["code"]),
        (400, &json!("bulk.too_many"))
    );

    // dopo un giorno la stampa sparisce, col file
    let id: Uuid = path.rsplit('/').next().unwrap().parse().unwrap();
    tenancy::run(tenant, async || {
        DocumentBundle::query()
            .filter(DocumentBundle::id.eq(id))
            .update_values(values! { created_at: db::raw!("created_at - interval '25 hours'") })
            .await
    })
    .await
    .unwrap();
    document_bundles::expire().await.unwrap();
    assert_eq!(call(&ctx, &c, "GET", &path, None).await.status, 404);
}

/// Un servizio PDF finto che rimanda ciò che riceve: il «PDF» unito è l'HTML dei documenti in
/// ordine, così si legge cosa c'è dentro (nei PDF veri il testo è compresso).
async fn echo_pdf_service(app: &laravel::Application) {
    let router = axum::Router::new()
        .fallback(async |body: axum::body::Bytes| body)
        .layer(axum::extract::DefaultBodyLimit::disable());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let state = laravel::resolve::<app::AppState>().await.unwrap();
    app.swap(app::AppState {
        pdf_service: Some(url.into()),
        ..app::AppState::clone(&state)
    });
}

/// I testi ci sono tutti e in quest'ordine.
#[track_caller]
fn in_order(page: &str, texts: &[&str]) {
    let at: Vec<usize> = texts
        .iter()
        .map(|t| page.find(t).unwrap_or_else(|| panic!("manca «{t}»")))
        .collect();
    assert!(at.is_sorted(), "{texts:?}: {at:?}");
}

#[laravel::test]
async fn lettere_richieste_e_verbali(app: laravel::Application) {
    let ctx = setup(&app).await;
    echo_pdf_service(&app).await;
    let tenant = ctx.tenant(&ctx.a).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let send_as = |who: &str, method: &'static str, path: String, body: Value| {
        let (ctx, who) = (&ctx, who.to_owned());
        async move { ok(call(ctx, &who, method, &path, Some(body)).await) }
    };
    let new = |path: &str, body: Value| {
        let sent = send_as(&c, "POST", path.to_owned(), body);
        async move { sent.await["id"].as_str().unwrap().to_owned() }
    };
    // un'associazione nel registro sportivo: le sue quote vanno nel riepilogo per il 730
    let entity = new(
        "/api/legal-entities",
        json!({"code": "asd", "name": "ASD", "legal_form": "asd", "tax_code": "01234567897",
            "fiscal_year_start_month": 1,
            "registrations": [{"registry": "sport_registry", "number": "RAS-1"}]}),
    )
    .await;
    let unit = new(
        "/api/units",
        json!({"code": "sede", "name": "Sede", "legal_entity_id": entity, "active": true}),
    )
    .await;

    // due lettere emesse e una no
    let mut letters = vec![];
    for (name, issue) in [("Marco", true), ("Sara", true), ("Pino", false)] {
        let p = person(&ctx, &c, name, "1980-01-01").await;
        let e = new(
            "/api/engagements",
            json!({"person_id": p, "section_id": unit, "classification": "sport_work",
                "role": "teacher", "valid_from": "2026-09-01",
                "rate": {"kind": "hourly", "amount_cents": 2500}}),
        )
        .await;
        if issue {
            send_as(
                &c,
                "POST",
                format!("/api/engagements/{e}/letter"),
                json!({}),
            )
            .await;
        }
        letters.push(json!(e));
    }

    // richieste dal portale: attestato e 730 approvati, un attestato respinto e uno in attesa
    let kind = new(
        "/api/offer-types",
        json!({"code": "corso-sport", "name": "Corso", "delivery": "group",
            "deduction_rule_code": "sport_i_quinquies"}),
    )
    .await;
    let offer = new(
        "/api/offers",
        json!({"code": "calcio", "name": "Calcio", "offer_type_id": kind, "section_id": unit,
            "status": "published", "starts_on": "2026-01-01", "ends_on": "2026-12-31"}),
    )
    .await;
    send_as(
        &c,
        "PUT",
        format!("/api/offers/{offer}/prices"),
        json!([{"code": "quota", "label": "Quota", "amount_cents": 15000,
            "revenue_nature": "specific_consideration", "deductible": true}]),
    )
    .await;
    let mom = new(
        "/api/persons",
        json!({"first_name": "Lia", "last_name": "Rizzi", "birth_date": "1985-02-02",
            "email": "lia.rizzi@example.org"}),
    )
    .await;
    let kid = person(&ctx, &c, "Nico", "2015-03-03").await;
    new(
        "/api/guardianships",
        json!({"guardian_id": mom, "ward_id": kid, "kind": "parent", "can_view": true,
            "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}),
    )
    .await;
    let enrollment = new(
        &format!("/api/offers/{offer}/enrollments"),
        json!({"person_id": kid, "notify": false}),
    )
    .await;
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{kid}/charges"),
        None,
    )
    .await);
    send_as(
        &c,
        "POST",
        "/api/payments".to_owned(),
        json!({"payer_person_id": mom, "method": "bank_transfer", "amount_cents": 15000,
            "received_on": "2026-11-02", "installment_ids": [charges[0]["installments"][0]["id"]]}),
    )
    .await;
    let m = crate::portal::account_for(&ctx, &c, &mom, "lia.rizzi@example.org").await;
    let mut requests = vec![];
    for (body, approve) in [
        (
            json!({"enrollment_id": enrollment, "purpose": "per la scuola"}),
            Some(true),
        ),
        (json!({"kind": "tax_summary", "year": 2026}), Some(true)),
        (
            json!({"enrollment_id": enrollment, "purpose": "per la palestra"}),
            Some(false),
        ),
        (
            json!({"enrollment_id": enrollment, "purpose": "per il comune"}),
            None,
        ),
    ] {
        let r = send_as(&m, "POST", "/api/portal/document-requests".to_owned(), body).await["id"]
            .clone();
        if let Some(approve) = approve {
            send_as(
                &c,
                "POST",
                format!("/api/document-requests/{}/decision", r.as_str().unwrap()),
                json!({"approve": approve, "reason": (!approve).then_some("doppione")}),
            )
            .await;
        }
        requests.push(r);
    }

    // beni: due consegnati, uno restituito, uno mai consegnato
    send_as(
        &c,
        "PUT",
        "/api/asset-categories".to_owned(),
        json!({"code": "strumenti", "name": "Strumenti", "mode": "item"}),
    )
    .await;
    let mut assets = vec![];
    for name in ["Clarinetto", "Tromba", "Oboe", "Tuba"] {
        let a = new(
            "/api/assets",
            json!({"name": name, "category": "strumenti", "section_id": unit,
                "status": "available", "condition": "good"}),
        )
        .await;
        if name != "Tuba" {
            let loan = new(
                "/api/asset-loans",
                json!({"asset_id": a, "person_id": kid, "kind": "free_loan"}),
            )
            .await;
            if name == "Oboe" {
                send_as(
                    &c,
                    "POST",
                    format!("/api/asset-loans/{loan}/return"),
                    json!({"condition_in": "good"}),
                )
                .await;
            }
        }
        assets.push(json!(a));
    }

    let before = untouched(tenant).await;
    let items = [
        ("asset", &assets[1]),
        ("engagement", &letters[1]),
        ("document_request", &requests[1]),
        ("asset", &assets[2]),
        ("engagement", &letters[2]),
        ("document_request", &requests[0]),
        ("document_request", &requests[2]),
        ("engagement", &letters[0]),
        ("document_request", &requests[3]),
        ("asset", &assets[3]),
        ("asset", &assets[0]),
    ];
    let texts = [
        "Tromba",
        "Sara Grest",
        "Riepilogo",
        "Attestato di frequenza",
        "Marco Grest",
        "Clarinetto",
    ];
    let (path, done) = printed(&ctx, &c, &items).await;
    let skip = |id: &Value, reason: &str| json!({"id": id, "reason": reason});
    assert_eq!(
        done["skipped"],
        json!([
            skip(&assets[2], "bundle.no_loan"),
            skip(&letters[2], "bundle.not_issued"),
            skip(&requests[2], "bundle.not_issued"),
            skip(&requests[3], "bundle.not_issued"),
            skip(&assets[3], "bundle.no_loan"),
        ])
    );
    let file = call(&ctx, &c, "GET", &format!("{path}/file"), None).await;
    let page = String::from_utf8_lossy(&file.raw);
    in_order(&page, &texts);
    for absent in ["Pino", "Oboe", "Tuba", "per la palestra", "per il comune"] {
        assert!(!page.contains(absent), "«{absent}» non ha un documento");
    }
    assert!(page.contains("per la scuola") && page.contains("150,00"));

    // l'ordine è quello chiesto, non quello dei record
    let (path, _) = printed(&ctx, &c, &items.into_iter().rev().collect::<Vec<_>>()).await;
    let file = call(&ctx, &c, "GET", &format!("{path}/file"), None).await;
    let back: Vec<&str> = texts.into_iter().rev().collect();
    in_order(&String::from_utf8_lossy(&file.raw), &back);
    assert_eq!(untouched(tenant).await, before, "niente emesso né cambiato");

    // chi gestisce solo i beni stampa i verbali, non lettere né richieste
    let keeper = crate::members::limited(&ctx, &c, "magazzino", &["loan.manage"]).await;
    assert_eq!(ask(&ctx, &keeper, &items[..1]).await.status, 201);
    for item in &items[1..3] {
        let denied = ask(&ctx, &keeper, &[*item]).await;
        assert_eq!(denied.status, 403, "{}: {}", item.0, denied.body);
    }

    // per l'altro ente quei record non esistono
    let b = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let list: Vec<Value> = items[..3]
        .iter()
        .map(|(kind, id)| json!({"kind": kind, "id": id}))
        .collect();
    let body = Some(json!({"items": list}));
    let r = send(
        &ctx.app,
        "POST",
        &ctx.b,
        "/api/document-bundles",
        Some(&b),
        body,
    )
    .await;
    let id = ok(r)["id"].as_str().unwrap().to_owned();
    document_bundles::build(
        ctx.tenant(&ctx.b).await,
        id.parse().unwrap(),
        "http://b.localhost",
    )
    .await
    .unwrap();
    let theirs = format!("/api/document-bundles/{id}");
    let seen = ok(send(&ctx.app, "GET", &ctx.b, &theirs, Some(&b), None).await);
    assert_eq!(seen["ready"], false);
    assert_eq!(
        seen["skipped"],
        json!([
            // come un bene inventato: nessuna consegna da stampare
            skip(&assets[1], "bundle.no_loan"),
            skip(&letters[1], "not_found"),
            skip(&requests[1], "not_found"),
        ])
    );
}

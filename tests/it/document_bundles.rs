//! I documenti di più record in un solo PDF: ordine e pagine, chi si salta e perché, permessi,
//! isolamento fra enti e account, limite, e niente che cambi nei dati.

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

/// Quante righe hanno le tabelle che una stampa non deve toccare, coi contatori e gli stati.
async fn untouched(tenant: Uuid) -> String {
    tenancy::run(tenant, async || {
        // SQL: un'impronta di più tabelle insieme
        app::sql::query(
            "select jsonb_build_array(
                (select jsonb_agg(to_jsonb(d) order by d.id) from fiscal_document d),
                (select jsonb_agg(to_jsonb(e) order by e.id) from estimate e),
                (select count(*) from issued_document),
                (select count(*) from message),
                (select jsonb_agg(to_jsonb(m) order by m.id) from membership m))::text",
        )
        .scalar_one::<String>()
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

    // due soci: uno con la tessera aperta, l'altro no
    let kind = post(
        "/api/membership-types",
        json!({"legal_entity_id": entity, "code": "socio", "name": "Socio", "period_kind": "fixed",
            "duration_months": 12, "fixed_start": "01-01", "admission_mode": "delegated"}),
    )
    .await["id"]
        .clone();
    let mut members = vec![];
    for name in ["Eva", "Ivo"] {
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
    let code = format!("t{}", Uuid::new_v4().simple());
    tenancy::run(tenant, async || {
        Membership::query()
            .filter(Membership::id.eq(eva))
            .update_values(values! { card_code: code.as_str() })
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
            ("membership", &members[1]),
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
        json!([{"id": members[1], "reason": "bundle.no_card"}, {"id": unknown, "reason": "not_found"}])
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

    assert_eq!(untouched(tenant).await, before, "niente emesso né cambiato");

    // nessuno ha un documento: finisce bene, senza file
    let (path, none) = printed(&ctx, &c, &[("membership", &members[1])]).await;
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

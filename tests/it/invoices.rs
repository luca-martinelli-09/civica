//! Fatture: bozze che non consumano numeri e diventano fatture immutabili all'emissione.

use crate::common::{Ctx, login, send, setup};
use crate::offers::{call, ok};
use serde_json::{Value, json};

/// Ente con partita IVA e un'organizzazione destinataria: (sessione, entità, organizzazione).
pub(crate) async fn issuer(ctx: &Ctx) -> (String, Value, Value) {
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let entity = ok(call(
        ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(
            json!({"code": "ssd", "name": "SSD Nuoto & Co", "legal_form": "ssd",
        "tax_code": "07654321012", "vat_number": "07654321012",
        "address": "Via Roma 1, 37060 Sona (VR)", "fiscal_year_start_month": 1}),
        ),
    )
    .await)["id"]
        .clone();
    let bar = ok(call(
        ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Bar Sport srl",
        "vat_number": "01234567897", "sdi_code": "abc1234", "email": "bar@example.org",
        "address": "Piazza Bra 10, 37121 Verona (VR)"})),
    )
    .await)["id"]
        .clone();
    (c, entity, bar)
}

/// Un PDF, o 503 quando il servizio PDF non risponde (come negli altri test).
pub(crate) fn is_pdf(r: &crate::common::Resp) -> bool {
    (r.status == 200 && r.raw.starts_with(b"%PDF")) || r.status == 503
}

pub(crate) fn lines() -> Value {
    json!([{"description": "Sponsorizzazione maglie", "unit_cents": 50000, "vat_rate": 22},
           {"description": "Corso aziendale", "quantity": 2, "unit_cents": 10000, "vat_rate": 0, "vat_nature": "N4"}])
}

#[laravel::test]
async fn bozze_senza_numero_ed_emissione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (c, entity, bar) = issuer(&ctx).await;
    let draft = |lines: Value| json!({"legal_entity_id": entity, "party_id": bar, "lines": lines});

    let bad = call(
        &ctx,
        &c,
        "POST",
        "/api/invoice-drafts",
        Some(draft(
            json!([{"description": "x", "unit_cents": 100, "vat_rate": 0}]),
        )),
    )
    .await;
    assert_eq!(
        bad.body["error"]["code"], "invoice.invalid",
        "a zero serve la natura"
    );
    let a = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/invoice-drafts",
        Some(draft(lines())),
    )
    .await);
    assert_eq!(
        (a["total_cents"].as_i64(), a["party_name"].as_str()),
        (Some(81000), Some("Bar Sport srl"))
    );
    let b = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/invoice-drafts",
        Some(draft(lines())),
    )
    .await);
    let (a, b) = (
        a["id"].as_str().unwrap().to_owned(),
        b["id"].as_str().unwrap().to_owned(),
    );

    // la bozza si modifica e si elimina; non ha XML, ha un PDF
    let one = json!([{"description": "Sponsorizzazione", "unit_cents": 10000, "vat_rate": 22}]);
    let changed = ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/invoice-drafts/{b}"),
        Some(draft(one)),
    )
    .await);
    assert_eq!(changed["total_cents"], 12200);
    assert_eq!(
        call(&ctx, &c, "GET", &format!("/api/invoices/{b}/xml"), None)
            .await
            .status,
        404
    );
    let pdf = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/invoice-drafts/{b}/pdf"),
        None,
    )
    .await;
    assert!(is_pdf(&pdf), "{} {}", pdf.status, pdf.body);
    assert_eq!(
        call(
            &ctx,
            &c,
            "DELETE",
            &format!("/api/invoice-drafts/{a}"),
            None
        )
        .await
        .status,
        204
    );
    let drafts = ok(call(&ctx, &c, "GET", "/api/invoice-drafts", None).await);
    assert_eq!(drafts.as_array().unwrap().len(), 1);

    // l'emissione dà il primo numero (la bozza eliminata non ne ha consumato) e tiene l'id
    let issued = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/invoice-drafts/{b}/issuance"),
        None,
    )
    .await);
    let year = &issued["issued_on"].as_str().unwrap()[..4];
    assert_eq!(
        (issued["id"].as_str(), issued["number"].as_str()),
        (Some(b.as_str()), Some(format!("{year}/0001").as_str()))
    );
    let xml = call(&ctx, &c, "GET", &format!("/api/invoices/{b}/xml"), None).await;
    assert!(
        String::from_utf8(xml.raw)
            .unwrap()
            .contains("<TipoDocumento>TD01</TipoDocumento>")
    );
    let pdf = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/fiscal-documents/{b}/pdf"),
        None,
    )
    .await;
    assert!(is_pdf(&pdf), "{} {}", pdf.status, pdf.body);
    assert!(
        ok(call(&ctx, &c, "GET", "/api/invoice-drafts", None).await)
            .as_array()
            .unwrap()
            .is_empty()
    );

    // emessa non si tocca più
    for (method, path) in [
        ("PUT", format!("/api/invoice-drafts/{b}")),
        ("DELETE", format!("/api/invoice-drafts/{b}")),
        ("POST", format!("/api/invoice-drafts/{b}/issuance")),
    ] {
        let r = call(&ctx, &c, method, &path, Some(draft(lines()))).await;
        assert_eq!(
            (r.status.as_u16(), r.body["error"]["code"].as_str()),
            (409, Some("invoice.issued")),
            "{method} {path}"
        );
    }

    let c2 = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/invoice-drafts",
        Some(draft(lines())),
    )
    .await);
    let second = ok(call(
        &ctx,
        &c,
        "POST",
        &format!(
            "/api/invoice-drafts/{}/issuance",
            c2["id"].as_str().unwrap()
        ),
        None,
    )
    .await);
    assert_eq!(second["number"], format!("{year}/0002"));

    // un altro ente non vede le bozze né le tocca
    let d = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/invoice-drafts",
        Some(draft(lines())),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let other = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let theirs = send(
        &ctx.app,
        "GET",
        &ctx.b,
        "/api/invoice-drafts",
        Some(&other),
        None,
    )
    .await;
    assert!(theirs.body.as_array().unwrap().is_empty());
    for method in ["DELETE", "GET"] {
        let path = if method == "GET" {
            format!("/api/invoice-drafts/{d}/pdf")
        } else {
            format!("/api/invoice-drafts/{d}")
        };
        assert_eq!(
            send(&ctx.app, method, &ctx.b, &path, Some(&other), None)
                .await
                .status,
            404,
            "{method}"
        );
    }
    let r = send(
        &ctx.app,
        "POST",
        &ctx.b,
        &format!("/api/invoice-drafts/{d}/issuance"),
        Some(&other),
        None,
    )
    .await;
    assert_eq!(r.status, 404);
}

#[laravel::test]
async fn nota_di_credito_elettronica(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (c, entity, bar) = issuer(&ctx).await;
    let issue = |lines: Value| json!({"legal_entity_id": entity, "party_id": bar, "lines": lines});
    let mixed = ok(call(&ctx, &c, "POST", "/api/invoices", Some(issue(lines()))).await);
    let (mixed_id, mixed_no) = (
        mixed["id"].as_str().unwrap().to_owned(),
        mixed["number"].as_str().unwrap().to_owned(),
    );
    let year = mixed_no[..4].to_owned();
    let note = |id: &str, body: Value| {
        let path = format!("/api/fiscal-documents/{id}/credit-note");
        let ctx = &ctx;
        let c = c.clone();
        async move { call(ctx, &c, "POST", &path, Some(body)).await }
    };

    // con più aliquote l'importo non basta: servono le righe; oltre il residuo no
    let r = note(&mixed_id, json!({"reason": "Sconto", "amount_cents": 1000})).await;
    assert_eq!(r.body["error"]["code"], "invoice.invalid", "{}", r.body);
    let r = note(
        &mixed_id,
        json!({"reason": "Sconto",
        "lines": [{"description": "Troppo", "unit_cents": 90000, "vat_rate": 22}]}),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "invoice.invalid");
    let first = ok(note(&mixed_id, json!({"reason": "Maglie non consegnate",
        "lines": [{"description": "Sponsorizzazione maglie", "unit_cents": 10000, "vat_rate": 22}]})).await);
    assert_eq!(first["number"], format!("NC{year}/0001"));
    let first_id = first["id"].as_str().unwrap();

    let xml = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/invoices/{first_id}/xml"),
        None,
    )
    .await;
    let text = String::from_utf8(xml.raw).unwrap();
    for piece in [
        "<TipoDocumento>TD04</TipoDocumento>".to_owned(),
        format!("<Numero>NC{year}/0001</Numero>"),
        "<ImportoTotaleDocumento>122.00</ImportoTotaleDocumento><Causale>Maglie non consegnate</Causale>".to_owned(),
        format!("<DatiFattureCollegate><IdDocumento>{mixed_no}</IdDocumento><Data>{}</Data></DatiFattureCollegate>",
                mixed["issued_on"].as_str().unwrap()),
        "<CodiceDestinatario>ABC1234</CodiceDestinatario>".to_owned(),
    ] {
        assert!(text.contains(&piece), "{piece} in {text}");
    }
    let pdf = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/fiscal-documents/{first_id}/pdf"),
        None,
    )
    .await;
    assert!(is_pdf(&pdf), "{} {}", pdf.status, pdf.body);

    // una sola aliquota: storno parziale per importo, poi il resto con le righe della fattura
    let single = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/invoices",
        Some(issue(json!([
        {"description": "Affitto palestra", "unit_cents": 20000, "vat_rate": 22}]))),
    )
    .await);
    let single_id = single["id"].as_str().unwrap().to_owned();
    let part = ok(note(
        &single_id,
        json!({"reason": "Ora non usata", "amount_cents": 5000}),
    )
    .await);
    assert_eq!(part["number"], format!("NC{year}/0002"));
    let r = note(
        &single_id,
        json!({"reason": "Troppo", "amount_cents": 20000}),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "invoice.invalid",
        "oltre il residuo"
    );
    ok(note(&single_id, json!({"reason": "Annullata"})).await);
    let r = note(&single_id, json!({"reason": "Ancora"})).await;
    assert_eq!(
        r.body["error"]["code"], "invoice.invalid",
        "già stornata del tutto"
    );

    let list = ok(call(&ctx, &c, "GET", "/api/invoices", None).await);
    let find = |id: &str| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(
        (
            find(&single_id)["credited_cents"].as_i64(),
            find(&mixed_id)["credited_cents"].as_i64()
        ),
        (Some(24400), Some(12200))
    );
    let n = find(first_id);
    assert_eq!(
        (
            n["kind"].as_str(),
            n["related_number"].as_str(),
            n["total_cents"].as_i64()
        ),
        (Some("credit_note"), Some(mixed_no.as_str()), Some(12200))
    );
    // anche nei documenti del soggetto, segnata come nota di credito
    let of_bar = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/parties/{}/invoices", bar.as_str().unwrap()),
        None,
    )
    .await);
    let listed = of_bar
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["id"] == first_id)
        .unwrap();
    assert_eq!(
        (listed["kind"].as_str(), listed["total_cents"].as_i64()),
        (Some("credit_note"), Some(12200))
    );
    assert!(
        listed["number"].as_str().unwrap().starts_with("NC"),
        "{listed}"
    );

    // senza `refund.approve` no; da un altro ente la fattura non c'è
    let senza = crate::members::limited(&ctx, &c, "fatturista", &["payment.record"]).await;
    let r = send(
        &ctx.app,
        "POST",
        &ctx.a,
        &format!("/api/fiscal-documents/{mixed_id}/credit-note"),
        Some(&senza),
        Some(json!({"reason": "x"})),
    )
    .await;
    assert_eq!(r.status, 403);
    let other = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let r = send(
        &ctx.app,
        "POST",
        &ctx.b,
        &format!("/api/fiscal-documents/{mixed_id}/credit-note"),
        Some(&other),
        Some(json!({"reason": "x"})),
    )
    .await;
    assert_eq!(r.status, 404);
}

#[laravel::test]
async fn invio_del_pdf_per_email(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (c, entity, bar) = issuer(&ctx).await;
    let mail = laravel::mail::fake();
    let body = |to: &str| json!({"recipient": to, "subject": "La fattura", "body": "Buongiorno,\n\nin allegato."});

    // il testo lo scrive chi invia: l'ente non ne fa un modello
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/email-notices/document-email/customization",
        None,
    )
    .await;
    assert_eq!(r.status, 404);
    let notices = ok(call(&ctx, &c, "GET", "/api/email-notices", None).await);
    assert!(!notices.to_string().contains("\"document-email\""));

    // la bozza non si invia
    let d = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/invoice-drafts",
        Some(json!({"legal_entity_id": entity, "party_id": bar, "lines": lines()})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/fiscal-documents/{d}/email"),
        Some(body("bar@example.org")),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "invoice.invalid", "{}", r.body);
    // nemmeno in blocco: si salta, senza fermare gli altri
    let bulk = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/fiscal-documents/emails",
        Some(json!({"fiscal_document_ids": [d]})),
    )
    .await);
    assert_eq!(bulk["done"], json!([]));
    assert_eq!(
        bulk["skipped"],
        json!([{"id": d, "reason": "invoice.invalid"}])
    );

    let invoice = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/invoice-drafts/{d}/issuance"),
        None,
    )
    .await);
    let number = invoice["number"].as_str().unwrap().to_owned();
    let proposed = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/fiscal-documents/{d}/email"),
        None,
    )
    .await);
    assert_eq!(proposed["recipient"], "bar@example.org");
    assert!(
        proposed["subject"]
            .as_str()
            .unwrap()
            .contains(&format!("Fattura {number}")),
        "{proposed}"
    );
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/fiscal-documents/{d}/email"),
        Some(body("non-una-email")),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "contact.email_invalid");

    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/fiscal-documents/{d}/email"),
        Some(body("Amministrazione@Bar.example")),
    )
    .await;
    if r.status == 503 {
        return; // senza servizio PDF non c'è niente da allegare
    }
    assert_eq!(r.status, 201, "{}", r.body);
    crate::common::send_queued(ctx.tenant(&ctx.a).await).await;
    mail.assert_sent_where::<app::delivery::TenantEmail>(|sent| {
        sent.has_to("amministrazione@bar.example")
            && sent.subject() == "La fattura"
            && sent.mailable().attachment.is_some()
    });
    let listed = ok(call(&ctx, &c, "GET", "/api/invoices", None).await);
    assert_eq!(listed[0]["emailed_to"], "amministrazione@bar.example");
    assert!(listed[0]["emailed_at"].is_string());
    let log = ok(call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/parties/{}/activity?category=documents",
            bar.as_str().unwrap()
        ),
        None,
    )
    .await);
    let sent = log["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["entity"] == "document_email")
        .expect("nel registro");
    assert!(
        sent["changes"]
            .to_string()
            .contains("amministrazione@bar.example"),
        "{sent}"
    );

    // anche il preventivo
    let estimate = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/estimates",
        Some(json!({"legal_entity_id": entity, "party_id": bar, "lines": lines()})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/estimates/{estimate}/email"),
        Some(body("bar@example.org")),
    )
    .await);
    let e = ok(call(&ctx, &c, "GET", "/api/estimates", None).await);
    assert_eq!(e[0]["emailed_to"], "bar@example.org");

    // senza `payment.record` non si invia; da un altro ente il documento non c'è
    let senza = crate::members::limited(&ctx, &c, "lettore", &["person.read"]).await;
    let r = send(
        &ctx.app,
        "POST",
        &ctx.a,
        &format!("/api/fiscal-documents/{d}/email"),
        Some(&senza),
        Some(body("x@example.org")),
    )
    .await;
    assert_eq!(r.status, 403);
    let other = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    for path in [
        format!("/api/fiscal-documents/{d}/email"),
        format!("/api/estimates/{estimate}/email"),
    ] {
        let r = send(
            &ctx.app,
            "POST",
            &ctx.b,
            &path,
            Some(&other),
            Some(body("x@example.org")),
        )
        .await;
        assert_eq!(r.status, 404, "{path}");
    }
}

#[laravel::test]
async fn righe_e_collegamenti_dei_documenti(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (c, entity, bar) = issuer(&ctx).await;
    let body = json!({"legal_entity_id": entity, "party_id": bar, "lines": lines()});
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let invoice = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/invoices",
        Some(body.clone()),
    )
    .await));
    let note = ok(call(&ctx, &c, "POST", &format!("/api/fiscal-documents/{invoice}/credit-note"),
        Some(json!({"reason": "Maglie non consegnate",
            "lines": [{"description": "Sponsorizzazione maglie", "unit_cents": 10000, "vat_rate": 22}]}))).await);
    let estimate = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/estimates",
        Some(body.clone()),
    )
    .await));
    let from_estimate = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/estimates/{estimate}/invoice"),
        None,
    )
    .await);
    let draft = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/invoice-drafts",
        Some(body),
    )
    .await));
    let get = |kind: &str, id: &str| {
        let path = format!("/api/billing-documents/{kind}/{id}/lines");
        let (ctx, c) = (&ctx, c.clone());
        async move { call(ctx, &c, "GET", &path, None).await }
    };

    let inv = ok(get("fiscal_document", &invoice).await);
    assert_eq!(inv["lines"][1]["quantity"], 2, "{inv}");
    assert_eq!(inv["references"][0]["kind"], "credit_note");
    assert_eq!(inv["references"][0]["number"], note["number"]);
    let nc = ok(get("fiscal_document", note["id"].as_str().unwrap()).await);
    assert_eq!(nc["lines"][0]["unit_cents"], 10000);
    assert_eq!(
        nc["references"][0]["id"],
        invoice.as_str(),
        "la fattura stornata"
    );
    let est = ok(get("estimate", &estimate).await);
    assert_eq!(est["lines"].as_array().unwrap().len(), 2);
    assert_eq!(est["references"][0]["kind"], "invoice");
    let born = from_estimate["id"].as_str().unwrap();
    assert_eq!(est["references"][0]["id"], born, "{from_estimate}");
    let back = ok(get("fiscal_document", born).await);
    assert_eq!(back["references"][0]["kind"], "estimate");
    let dr = ok(get("invoice_draft", &draft).await);
    assert_eq!(
        (
            dr["lines"].as_array().unwrap().len(),
            dr["references"].as_array().unwrap().len()
        ),
        (2, 0)
    );

    // tipo sbagliato o documento di un altro tipo: non c'è
    assert_eq!(get("estimate", &invoice).await.status, 404);
    assert_eq!(get("receipt", &invoice).await.status, 404);
    // da un altro ente nemmeno
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let r = send(
        &ctx.app,
        "GET",
        &ctx.b,
        &format!("/api/billing-documents/fiscal_document/{invoice}/lines"),
        Some(&bruno),
        None,
    )
    .await;
    assert_eq!(r.status, 404, "{}", r.body);
}

#[laravel::test]
async fn fatture_col_prefisso_e_numero_iniziale(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (c, entity, bar) = issuer(&ctx).await;
    let entity = entity.as_str().unwrap().to_owned();
    let path = format!("/api/legal-entities/{entity}");
    let set_prefix = async |prefix: &str| {
        let body = json!({"code": "ssd", "name": "SSD Nuoto & Co", "legal_form": "ssd",
            "tax_code": "07654321012", "vat_number": "07654321012",
            "address": "Via Roma 1, 37060 Sona (VR)", "fiscal_year_start_month": 1,
            "invoice_prefix": prefix});
        call(&ctx, &c, "PUT", &path, Some(body)).await
    };
    let issue = async || {
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/invoices",
            Some(json!({"legal_entity_id": entity, "party_id": bar, "lines": lines()})),
        )
        .await)
    };
    let next = async || {
        ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == entity.as_str())
            .unwrap()["next_invoice_number"]
            .clone()
    };
    let plain = issue().await;
    let year = plain["issued_on"].as_str().unwrap()[..4].to_owned();
    assert_eq!(plain["number"], format!("{year}/0001"));

    // al più 8: con anno e numero la fattura elettronica ne ammette 20
    let long = set_prefix("ABCDEFGHI").await;
    assert_eq!(
        long.body["error"]["code"],
        "legal_entity.invoice_prefix_invalid"
    );
    ok(set_prefix(" bso ").await);
    assert_eq!(next().await, format!("BSO-{year}/0001"));
    let counter = format!("{path}/invoice-counter");
    ok(call(&ctx, &c, "PUT", &counter, Some(json!({"next": 40}))).await);
    let first = issue().await;
    assert_eq!(first["number"], format!("BSO-{year}/0040"));
    let back = call(&ctx, &c, "PUT", &counter, Some(json!({"next": 40}))).await;
    assert_eq!(
        (back.status.as_u16(), back.body["error"]["code"].as_str()),
        (409, Some("legal_entity.invoice_counter_backwards"))
    );

    // il numero è nell'XML, e il progressivo d'invio non si ripete cambiando prefisso
    ok(set_prefix("ALTRO").await);
    let second = issue().await;
    assert_eq!(second["number"], format!("ALTRO-{year}/0001"));
    let xml = async |i: &Value| {
        let path = format!("/api/invoices/{}/xml", i["id"].as_str().unwrap());
        String::from_utf8(call(&ctx, &c, "GET", &path, None).await.raw.to_vec()).unwrap()
    };
    let sent = [xml(&plain).await, xml(&first).await, xml(&second).await];
    assert!(sent[1].contains(&format!("<Numero>BSO-{year}/0040</Numero>")));
    let yy = &year[2..];
    for (x, progressive) in sent.iter().zip(["00001", "F00001", "F00002"]) {
        let wanted = progressive.replacen("0", &format!("{yy}0"), 1);
        assert!(
            x.contains(&format!("<ProgressivoInvio>{wanted}</ProgressivoInvio>")),
            "{wanted}: {x}"
        );
    }

    // la nota di credito resta nel suo sezionale e cita la fattura col prefisso
    let note = ok(call(
        &ctx,
        &c,
        "POST",
        &format!(
            "/api/fiscal-documents/{}/credit-note",
            first["id"].as_str().unwrap()
        ),
        Some(json!({"reason": "Errore"})),
    )
    .await);
    assert_eq!(note["number"], format!("NC{year}/0001"));
    assert!(xml(&note).await.contains(&format!("BSO-{year}/0040")));

    // senza prefisso si riprende la serie di prima
    ok(set_prefix("").await);
    assert_eq!(issue().await["number"], format!("{year}/0002"));

    // il riepilogo per il commercialista: la serie BSO parte da 40 e ha un buco dopo la ripartenza
    ok(set_prefix("bso").await);
    ok(call(&ctx, &c, "PUT", &counter, Some(json!({"next": 44}))).await);
    issue().await;
    let period = format!("legal_entity_id={entity}&from={year}-01-01&to={year}-12-31");
    let series = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/fiscal/series?{period}"),
        None,
    )
    .await);
    let of = |kind: &str, code: &str| {
        series
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["kind"] == kind && s["series"] == code)
            .unwrap_or_else(|| panic!("{kind} {code}: {series}"))
            .clone()
    };
    let bso = of("invoice", "BSO");
    assert_eq!(bso["missing"], json!([{"from": 41, "to": 43}]));
    assert_eq!(
        (&bso["starts_at"], &bso["count"], &bso["total_cents"]),
        (&json!(40), &json!(2), &json!(162_000))
    );
    let plain = of("invoice", "");
    assert_eq!(
        (&plain["missing"], &plain["last"], &plain["out_of_order"]),
        (&json!([]), &json!(2), &json!(0))
    );
    assert_eq!(of("credit_note", "fe")["total_cents"], -81_000);

    // il registro in Excel: una riga per documento, con imponibile, IVA e lo storno in negativo
    let path = format!("/api/lists/fiscal_documents/file?{period}&format=xlsx");
    let rows = app::tabular::read(&call(&ctx, &c, "GET", &path, None).await.raw).unwrap();
    assert_eq!(rows.len(), 7, "intestazione, cinque fatture e uno storno");
    let at = |r: &Vec<app::tabular::Cell>, h: &str| {
        let i = rows[0]
            .iter()
            .position(|c| app::actions::lists::text(c) == h)
            .unwrap();
        app::actions::lists::text(&r[i])
    };
    let note = rows
        .iter()
        .find(|r| at(r, "Tipo") == "Nota di credito")
        .unwrap();
    assert_eq!(
        (at(note, "Imponibile"), at(note, "IVA"), at(note, "Totale")),
        ("-700".into(), "-110".into(), "-810".into())
    );
    assert_eq!(at(note, "Riferito a"), format!("BSO-{year}/0040"));
    let path = format!("/api/lists/fiscal_series/file?{period}&format=csv");
    let csv = String::from_utf8(call(&ctx, &c, "GET", &path, None).await.raw.to_vec()).unwrap();
    assert!(csv.contains("41-43"), "{csv}");
}

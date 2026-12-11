//! Fatture: bozze che non consumano numeri e diventano fatture immutabili all'emissione.

use crate::common::{Ctx, login, send, setup};
use crate::offerte::{call, ok};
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
        &format!("/api/invoice-drafts/{b}/issue"),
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
        ("POST", format!("/api/invoice-drafts/{b}/issue")),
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
        &format!("/api/invoice-drafts/{}/issue", c2["id"].as_str().unwrap()),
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
        &format!("/api/invoice-drafts/{d}/issue"),
        Some(&other),
        None,
    )
    .await;
    assert_eq!(r.status, 404);
}

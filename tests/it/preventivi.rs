//! Preventivi: numerati per entità e anno, modificabili finché sono aperti, accettati o rifiutati;
//! «Trasforma in fattura» emette una volta sola la fattura con le stesse righe, collegata.

use crate::common::{login, setup};
use crate::offerte::{call, ok};
use serde_json::json;

#[laravel::test]
async fn preventivo_che_diventa_fattura(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let entity = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(json!({"code": "ssd", "name": "SSD Nuoto & Co",
        "legal_form": "ssd", "tax_code": "07654321012", "vat_number": "07654321012",
        "address": "Via Roma 1, 37060 Sona (VR)", "fiscal_year_start_month": 1})),
    )
    .await)["id"]
        .clone();
    let bar = ok(call(&ctx, &c, "POST", "/api/organizations", Some(json!({"name": "Bar Sport srl",
        "vat_number": "01234567897", "sdi_code": "abc1234", "address": "Piazza Bra 10, 37121 Verona (VR)"}))).await)["id"].clone();
    let lines =
        json!([{"description": "Sponsorizzazione maglie", "unit_cents": 50000, "vat_rate": 22}]);
    let input = |lines: serde_json::Value| {
        json!({"legal_entity_id": entity, "organization_id": bar,
        "issued_on": "2026-11-03", "valid_until": "2026-12-03", "lines": lines, "notes": "Pagamento a 30 giorni"})
    };

    let bad = call(
        &ctx,
        &c,
        "POST",
        "/api/estimates",
        Some(input(
            json!([{"description": "x", "unit_cents": 100, "vat_rate": 0}]),
        )),
    )
    .await;
    assert_eq!(
        bad.body["error"]["code"], "invoice.invalid",
        "a zero serve la natura"
    );
    let first = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/estimates",
        Some(input(lines.clone())),
    )
    .await);
    assert_eq!(
        (
            first["number"].as_str(),
            first["total_cents"].as_i64(),
            first["status"].as_str()
        ),
        (Some("P2026/0001"), Some(61000), Some("open"))
    );
    let id = first["id"].as_str().unwrap().to_owned();
    let second = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/estimates",
        Some(input(lines.clone())),
    )
    .await);
    assert_eq!(second["number"], "P2026/0002");

    // aperto si modifica; rifiutato non diventa fattura; riaperto e accettato sì, una volta sola
    let more = json!([{"description": "Sponsorizzazione maglie", "unit_cents": 50000, "vat_rate": 22},
        {"description": "Corso aziendale", "quantity": 2, "unit_cents": 10000, "vat_rate": 0, "vat_nature": "N4"}]);
    let changed = ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/estimates/{id}"),
        Some(input(more)),
    )
    .await);
    assert_eq!(changed["total_cents"], 50000 + 11000 + 20000);
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/estimates/{id}/status"),
        Some(json!({"status": "rejected"})),
    )
    .await);
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/estimates/{id}/invoice"),
        None,
    )
    .await;
    assert_eq!(r.body["error"]["code"], "invoice.invalid", "rifiutato");
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/estimates/{id}/status"),
        Some(json!({"status": "accepted"})),
    )
    .await);
    let invoice = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/estimates/{id}/invoice"),
        None,
    )
    .await);
    assert_eq!(
        (invoice["number"].as_str(), invoice["total_cents"].as_i64()),
        (Some("2026/0001"), Some(81000))
    );
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/estimates/{id}/invoice"),
        None,
    )
    .await;
    assert_eq!(
        r.body["error"]["detail"],
        "il preventivo è già diventato una fattura"
    );
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/estimates/{id}"),
        Some(input(lines.clone())),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "invoice.invalid",
        "fatturato non si modifica"
    );

    let list = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/organizations/{}/estimates", bar.as_str().unwrap()),
        None,
    )
    .await);
    let invoiced = list
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id.as_str())
        .unwrap();
    assert_eq!(
        (
            invoiced["status"].as_str(),
            invoiced["invoice_number"].as_str()
        ),
        (Some("invoiced"), Some("2026/0001"))
    );
    let invoices = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/organizations/{}/invoices", bar.as_str().unwrap()),
        None,
    )
    .await);
    assert_eq!(invoices.as_array().unwrap().len(), 1);
}

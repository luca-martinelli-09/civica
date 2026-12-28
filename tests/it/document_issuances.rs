//! L'emissione in blocco: anteprima senza tracce, numeri in ordine di data e senza buchi, niente
//! doppioni se si ripete, permessi, isolamento fra enti, e nessun messaggio.

use crate::common::{Ctx, login, send, setup};
use crate::invoices::{issuer, lines};
use crate::offers::{call, ok, person};
use app::sql::Fetch as _;
use app::tenancy;
use serde_json::{Value, json};
use uuid::Uuid;

async fn issue(
    ctx: &Ctx,
    c: &str,
    kind: &str,
    ids: &[&Value],
    preview: bool,
) -> crate::common::Resp {
    let body = json!({"kind": kind, "ids": ids, "year": 2026, "preview": preview});
    call(ctx, c, "POST", "/api/document-issuances", Some(body)).await
}

/// Documenti, contatori, bozze, eventi e messaggi: ciò che un'anteprima non deve cambiare.
async fn state(tenant: Uuid) -> String {
    tenancy::run(tenant, async || {
        // SQL: un'impronta di più tabelle insieme
        app::sql::query(
            "select jsonb_build_array(
                (select jsonb_agg(to_jsonb(d) order by d.id) from fiscal_document d),
                (select jsonb_agg(to_jsonb(k) order by k.kind, k.series, k.year) from document_counter k),
                (select jsonb_agg(to_jsonb(b) order by b.id) from invoice_draft b),
                (select count(*) from issued_document),
                (select count(*) from domain_event),
                (select count(*) from message))::text",
        )
        .scalar_one::<String>()
        .await
    })
    .await
    .unwrap()
}

async fn messages(tenant: Uuid) -> i64 {
    tenancy::run(tenant, async || {
        app::sql::query("select count(*) from message")
            .scalar_one()
            .await
    })
    .await
    .unwrap()
}

/// Id e numero dei documenti emessi, nell'ordine.
fn numbers(out: &Value) -> Vec<(&Value, &str)> {
    out["issued"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (&i["id"], i["number"].as_str().unwrap_or("")))
        .collect()
}

#[laravel::test]
async fn fatture_dalle_bozze(app: laravel::Application) {
    let ctx = setup(&app).await;
    let tenant = ctx.tenant(&ctx.a).await;
    let (c, entity, bar) = issuer(&ctx).await;
    let nameless = person(&ctx, &c, "Senza", "1980-01-01").await;
    let mut drafts = vec![];
    for party in [&bar, &json!(nameless), &bar] {
        let body = json!({"legal_entity_id": entity, "party_id": party, "lines": lines()});
        drafts.push(
            ok(call(&ctx, &c, "POST", "/api/invoice-drafts", Some(body)).await)["id"].clone(),
        );
    }
    let unknown = json!(Uuid::new_v4());
    let ids = [&unknown, &drafts[2], &drafts[1], &drafts[0], &drafts[2]];

    let before = state(tenant).await;
    let preview = ok(issue(&ctx, &c, "invoice", &ids, true).await);
    assert_eq!(state(tenant).await, before, "l'anteprima non lascia niente");
    // la bozza senza codice fiscale in mezzo non consuma un numero
    let year = tenancy::today_offline().format("%Y").to_string();
    let (one, two) = (format!("{year}/0001"), format!("{year}/0002"));
    assert_eq!(
        numbers(&preview),
        [(&drafts[0], one.as_str()), (&drafts[2], two.as_str())]
    );
    assert_eq!(preview["skipped"][0]["id"], drafts[1]);
    assert_eq!(preview["skipped"][0]["reason"], "invoice.invalid");
    assert!(preview["skipped"][0]["detail"].is_string(), "{preview}");
    assert_eq!(
        preview["skipped"][1],
        json!({"id": unknown, "reason": "not_found", "detail": null})
    );

    let sent = messages(tenant).await;
    let done = ok(issue(&ctx, &c, "invoice", &ids, false).await);
    assert_eq!(done, preview, "si emette ciò che l'anteprima ha mostrato");
    assert_eq!(
        done["issued"][0]["document"],
        json!({"kind": "fiscal_document", "id": drafts[0]})
    );
    assert_eq!(messages(tenant).await, sent, "nessuna email");

    // ripetuta: niente di nuovo
    let after = state(tenant).await;
    let again = ok(issue(&ctx, &c, "invoice", &ids, false).await);
    assert_eq!(again["issued"], json!([]));
    assert_eq!(state(tenant).await, after);

    // permessi dell'emissione singola, e per l'altro ente le bozze non esistono
    let reader = crate::members::limited(&ctx, &c, "lettrice", &["person.read"]).await;
    for kind in ["invoice", "receipt", "tax_summary"] {
        assert_eq!(
            issue(&ctx, &reader, kind, &[&drafts[1]], true).await.status,
            403
        );
    }
    let b = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let body = Some(json!({"kind": "invoice", "ids": [drafts[1]]}));
    let other = ok(send(
        &ctx.app,
        "POST",
        &ctx.b,
        "/api/document-issuances",
        Some(&b),
        body,
    )
    .await);
    assert_eq!(other["skipped"][0]["reason"], "not_found");
    let none = issue(&ctx, &c, "invoice", &[], true).await;
    assert_eq!(none.body["error"]["code"], "bulk.target_empty");
}

#[laravel::test]
async fn ricevute_e_730(app: laravel::Application) {
    let ctx = setup(&app).await;
    let tenant = ctx.tenant(&ctx.a).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let new = |path: String, body: Value| {
        let (ctx, c) = (&ctx, c.clone());
        async move { ok(call(ctx, &c, "POST", &path, Some(body)).await)["id"].clone() }
    };
    let entity = new(
        "/api/legal-entities".into(),
        json!({"code": "asd", "name": "ASD", "legal_form": "asd", "tax_code": "01234567897",
            "fiscal_year_start_month": 1,
            "registrations": [{"registry": "sport_registry", "number": "RAS-1"}]}),
    )
    .await;
    let unit = new(
        "/api/units".into(),
        json!({"code": "sede", "name": "Sede", "legal_entity_id": entity, "active": true}),
    )
    .await;
    let kind = new(
        "/api/offer-types".into(),
        json!({"code": "corso-sport", "name": "Corso", "delivery": "group",
            "deduction_rule_code": "sport_i_quinquies"}),
    )
    .await;
    let offer = new(
        "/api/offers".into(),
        json!({"code": "calcio", "name": "Calcio", "offer_type_id": kind, "section_id": unit,
            "status": "published"}),
    )
    .await;
    let offer = offer.as_str().unwrap();
    let price = json!([{"code": "quota", "label": "Quota", "amount_cents": 15000,
        "revenue_nature": "specific_consideration", "deductible": true}]);
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(price),
    )
    .await);
    let kid = person(&ctx, &c, "Teo", "2015-03-01").await;
    let mom = json!(person(&ctx, &c, "Mamma", "1985-03-01").await);
    new(
        format!("/api/offers/{offer}/enrollments"),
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
    let rate = &charges[0]["installments"][0]["id"];
    // registrati alla rinfusa: i numeri seguono il giorno dell'incasso
    let mut payments = vec![];
    for day in ["2026-11-20", "2026-11-02", "2026-11-10"] {
        payments.push(
            new(
                "/api/payments".into(),
                json!({"payer_person_id": mom, "method": "bank_transfer", "amount_cents": 1000,
                    "received_on": day, "installment_ids": [rate], "issue_receipt": false}),
            )
            .await,
        );
    }
    let ids: Vec<&Value> = payments.iter().collect();
    let tax = [&mom, &json!(kid)];
    let empty = ok(issue(&ctx, &c, "tax_summary", &tax, true).await);
    assert_eq!(
        empty["issued"],
        json!([]),
        "senza ricevute non c'è detrazione"
    );

    let before = state(tenant).await;
    let preview = ok(issue(&ctx, &c, "receipt", &ids, true).await);
    assert_eq!(state(tenant).await, before);
    let expected = [
        (&payments[1], "2026/0001"),
        (&payments[2], "2026/0002"),
        (&payments[0], "2026/0003"),
    ];
    assert_eq!(numbers(&preview), expected);
    // due clic insieme: ogni incasso ha una sola ricevuta
    let sent = messages(tenant).await;
    let (x, y) = tokio::join!(
        issue(&ctx, &c, "receipt", &ids, false),
        issue(&ctx, &c, "receipt", &ids, false)
    );
    let (x, y) = (ok(x), ok(y));
    let (won, lost) = if x["issued"] == json!([]) {
        (y, x)
    } else {
        (x, y)
    };
    assert_eq!(numbers(&won), expected);
    assert_eq!(lost["issued"], json!([]));
    for skipped in lost["skipped"].as_array().unwrap() {
        assert_eq!(skipped["reason"], "receipt.exists");
    }

    // il 730: chi paga sì, il figlio no; una volta sola per anno
    let done = ok(issue(&ctx, &c, "tax_summary", &tax, false).await);
    assert_eq!(done["issued"][0]["id"], mom);
    assert_eq!(done["issued"][0]["number"], Value::Null);
    assert_eq!(done["issued"][0]["document"]["kind"], "issued_document");
    assert_eq!(done["skipped"][0]["reason"], "issuance.tax_empty");
    let again = ok(issue(&ctx, &c, "tax_summary", &tax[..1], false).await);
    assert_eq!(again["skipped"][0]["reason"], "issuance.tax_exists");
    assert_eq!(messages(tenant).await, sent, "nessuna email");

    // ciò che si è emesso si stampa in un solo PDF
    let documents: Vec<&Value> = [&won, &done]
        .iter()
        .flat_map(|o| o["issued"].as_array().unwrap())
        .map(|i| &i["document"])
        .collect();
    let id = new("/api/document-bundles".into(), json!({"items": documents})).await;
    let id = id.as_str().unwrap();
    app::actions::document_bundles::build(tenant, id.parse().unwrap(), "http://a.localhost")
        .await
        .unwrap();
    let printed = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/document-bundles/{id}"),
        None,
    )
    .await);
    assert_eq!(
        (&printed["ready"], &printed["skipped"]),
        (&json!(true), &json!([]))
    );
}

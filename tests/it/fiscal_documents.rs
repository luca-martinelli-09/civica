//! «Fatture e preventivi» a pagine (`/billing-documents`): fatture, note di credito, bozze e
//! preventivi in un elenco solo, coi filtri, l'ordine e la somma di tutti i filtrati nell'API, 400
//! sui valori che non si leggono, e l'altro ente che non vede nulla.

use crate::common::{login, send, setup};
use crate::invoices::{issuer, lines};
use crate::offers::{call, ok};
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};
use uuid::Uuid;

fn field(v: &Value, key: &str) -> Vec<Value> {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r[key].clone())
        .collect()
}

#[laravel::test]
async fn documenti_a_pagine_filtrati_e_ordinati(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (c, entity, bar) = issuer(&ctx).await;
    let pizza = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Pizzeria Due", "vat_number": "01234567897",
            "address": "Via Mazzini 2, 37121 Verona (VR)"})),
    )
    .await)["id"]
        .clone();
    let one_line =
        json!([{"description": "Affitto palestra", "unit_cents": 20000, "vat_rate": 22}]);
    // fattura al bar (810 €), fattura alla pizzeria (244 €) poi stornata di 10 €, bozza al bar,
    // preventivo alla pizzeria (122 €) inviato per email
    let a = ok(call(&ctx, &c, "POST", "/api/invoices",
        Some(json!({"legal_entity_id": entity, "party_id": bar, "issued_on": "2026-03-10", "lines": lines()}))).await);
    let b = ok(call(&ctx, &c, "POST", "/api/invoices",
        Some(json!({"legal_entity_id": entity, "party_id": pizza, "issued_on": "2026-05-20", "lines": one_line}))).await);
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!(
            "/api/fiscal-documents/{}/credit-note",
            b["id"].as_str().unwrap()
        ),
        Some(json!({"reason": "Sconto", "amount_cents": 1000})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/invoice-drafts",
        Some(json!({"legal_entity_id": entity, "party_id": bar, "lines": lines()})),
    )
    .await);
    let estimate = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/estimates",
        Some(
            json!({"legal_entity_id": entity, "party_id": pizza, "issued_on": "2026-04-01",
            "lines": [{"description": "Corso", "unit_cents": 10000, "vat_rate": 22}]}),
        ),
    )
    .await);
    let estimate_id: Uuid = estimate["id"].as_str().unwrap().parse().unwrap();
    tenancy::run(ctx.tenant(&ctx.a).await, async || {
        sql::query("insert into document_email (estimate_id, document, recipient, subject) values ($1, 'Preventivo', 'pizza@example.org', 'Preventivo')")
            .bind(estimate_id)
            .exec()
            .await
    })
    .await
    .unwrap();

    let list = |query: &str| {
        let path = format!("/api/billing-documents?{query}");
        let ctx = &ctx;
        let c = c.clone();
        async move { call(ctx, &c, "GET", &path, None).await }
    };

    // tutti: le bozze in cima, poi dai più recenti; la somma conta la nota in negativo
    let all = ok(list("").await);
    assert_eq!(all["total"], 5, "{all}");
    let kinds = field(&all, "kind");
    assert_eq!(kinds[0], "draft");
    assert!(kinds.contains(&json!("credit_note")));
    let sum: i64 = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["total_cents"].as_i64().unwrap())
        .sum();
    assert_eq!(all["total_cents"], sum);
    let note = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["kind"] == "credit_note")
        .unwrap();
    assert!(note["total_cents"].as_i64().unwrap() < 0);
    assert_eq!(note["related_number"], b["number"]);
    let names: Vec<_> = all["recipients"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].clone())
        .collect();
    assert_eq!(names, vec![json!("Bar Sport srl"), json!("Pizzeria Due")]);

    // pagine: due righe per pagina, la terza ha l'ultima; oltre la fine vuota
    let p1 = ok(list("sort=date&per_page=2").await);
    let p3 = ok(list("sort=date&per_page=2&page=3").await);
    assert_eq!(
        (field(&p1, "kind").len(), p1["total"].clone()),
        (2, json!(5))
    );
    assert_eq!(field(&p1, "issued_on")[0], "2026-03-10");
    assert_eq!(
        field(&p3, "kind"),
        vec![json!("draft")],
        "le bozze in fondo, in ordine crescente"
    );
    let past = ok(list("page=9").await);
    assert_eq!(
        (
            field(&past, "id").len(),
            past["total"].clone(),
            past["total_cents"].clone()
        ),
        (0, json!(5), all["total_cents"].clone()),
        "oltre la fine il totale e la somma restano"
    );

    // ogni filtro
    let count = |v: Value| v["total"].as_i64().unwrap();
    assert_eq!(count(ok(list("kind=invoice").await)), 2);
    assert_eq!(count(ok(list("kind=credit_note").await)), 1);
    assert_eq!(count(ok(list("kind=draft").await)), 1);
    assert_eq!(count(ok(list("kind=estimate").await)), 1);
    assert_eq!(count(ok(list("status=issued").await)), 3);
    assert_eq!(count(ok(list("status=open").await)), 1);
    let pizza_id = pizza.as_str().unwrap();
    assert_eq!(count(ok(list(&format!("party_id={pizza_id}")).await)), 3);
    assert_eq!(
        count(ok(list("from=2026-03-01&to=2026-04-30").await)),
        2,
        "fattura al bar e preventivo"
    );
    assert_eq!(
        count(ok(list("amount_min=24400").await)),
        3,
        "810 € (anche la bozza) e 244 €"
    );
    assert_eq!(
        count(ok(list("amount_max=1000").await)),
        1,
        "la nota, in valore assoluto"
    );
    assert_eq!(count(ok(list("emailed=true").await)), 1);
    assert_eq!(count(ok(list("emailed=false").await)), 4);
    assert_eq!(count(ok(list("q=pizzeria").await)), 3);
    assert_eq!(count(ok(list("q=P2026").await)), 1);

    // ordini
    let amounts = |v: &Value| -> Vec<i64> {
        field(v, "total_cents")
            .iter()
            .map(|t| t.as_i64().unwrap().abs())
            .collect()
    };
    let up = amounts(&ok(list("sort=amount").await));
    assert!(up.windows(2).all(|w| w[0] <= w[1]), "{up:?}");
    let down = amounts(&ok(list("sort=-amount").await));
    assert!(down.windows(2).all(|w| w[0] >= w[1]), "{down:?}");
    let by_name = field(&ok(list("sort=recipient").await), "party_name");
    assert_eq!(by_name.first(), Some(&json!("Bar Sport srl")));
    assert_eq!(
        field(&ok(list("sort=-recipient").await), "party_name").first(),
        Some(&json!("Pizzeria Due"))
    );
    let numbers = field(&ok(list("sort=number&kind=invoice").await), "number");
    assert_eq!(numbers, vec![a["number"].clone(), b["number"].clone()]);

    // 400 sui valori che non si leggono
    for bad in [
        "sort=colore",
        "kind=ricevuta",
        "status=pagato",
        "party_id=x",
        "from=ieri",
        "emailed=forse",
        "amount_min=dieci",
    ] {
        assert_eq!(list(bad).await.status, 400, "{bad}");
    }

    // l'altro ente non vede nulla
    let other = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let r = send(
        &ctx.app,
        "GET",
        &ctx.b,
        "/api/billing-documents",
        Some(&other),
        None,
    )
    .await;
    if r.status.is_success() {
        assert_eq!(r.body["total"], 0, "l'altro ente non vede i documenti");
        assert_eq!(r.body["recipients"], json!([]));
    }
}

#[laravel::test]
async fn numeri_oltre_le_quattro_cifre_interi(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (c, entity, bar) = issuer(&ctx).await;
    let first = ok(call(&ctx, &c, "POST", "/api/invoices",
        Some(json!({"legal_entity_id": entity, "party_id": bar, "issued_on": "2026-03-10", "lines": lines()}))).await);
    assert_eq!(first["number"], "2026/0001");
    // la serie arriva a 12344: la prossima è la 12345, non tagliata a «1234»
    tenancy::run(ctx.tenant(&ctx.a).await, async || {
        sql::query("update document_counter set last_number = 12344 where kind = 'invoice'")
            .exec()
            .await
    })
    .await
    .unwrap();
    let big = ok(call(&ctx, &c, "POST", "/api/invoices",
        Some(json!({"legal_entity_id": entity, "party_id": bar, "issued_on": "2026-03-11", "lines": lines()}))).await);
    assert_eq!(big["number"], "2026/12345");
    let list = ok(call(&ctx, &c, "GET", "/api/billing-documents?sort=date", None).await);
    assert_eq!(
        field(&list, "number"),
        [json!("2026/0001"), json!("2026/12345")]
    );
    let invoices = ok(call(&ctx, &c, "GET", "/api/invoices", None).await);
    assert!(
        invoices
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["number"] == "2026/12345"),
        "{invoices}"
    );
}

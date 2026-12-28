//! Gli importi delle rate di un addebito cambiati a mano, con lo stesso totale: la prima rata
//! pagata 220 € su 225 e la seconda che prende i 5 €.

use crate::common::{login, setup};
use crate::offers::{call, ok, person, structure};
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};

#[laravel::test]
async fn importi_delle_rate_con_lo_stesso_totale(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: &Value| v["id"].as_str().unwrap().to_owned();
    ok(call(&ctx, &c, "PUT", "/api/installment-plans", Some(json!({"code": "due-rate", "name": "Due rate",
        "lines": [{"share_bp": 10000, "due_rule": {"kind": "monthly", "day_of_month": 28, "count": 2}}]}))).await);
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = id(&ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "piano", "name": "Pianoforte",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await));
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/prices"), Some(json!([
        {"code": "corso", "label": "Corso", "amount_cents": 45000, "revenue_nature": "specific_consideration",
         "installment_plan": "due-rate"}]))).await);
    let (ada, bea) = (
        person(&ctx, &c, "Ada", "2014-04-01").await,
        person(&ctx, &c, "Bea", "2013-04-01").await,
    );
    for p in [&ada, &bea] {
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": p})),
        )
        .await);
    }
    let charge_of = |p: String| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            ok(call(ctx, &c, "GET", &format!("/api/persons/{p}/charges"), None).await)[0].clone()
        }
    };
    let charge = charge_of(ada.clone()).await;
    let rates = charge["installments"].as_array().unwrap().clone();
    assert_eq!(
        rates
            .iter()
            .map(|r| r["amount_cents"].clone())
            .collect::<Vec<_>>(),
        [json!(22500), json!(22500)]
    );
    // la prima rata pagata 220 €, con la ricevuta
    let paid = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": ada,
        "method": "bank_transfer", "amount_cents": 22000, "received_on": "2026-12-23",
        "installment_ids": [rates[0]["id"]]})),
    )
    .await);
    assert!(paid["receipt"]["id"].is_string(), "{paid}");
    let path = format!("/api/charges/{}/installments", id(&charge));
    let put = |body: Value| {
        let (ctx, c, path) = (&ctx, c.clone(), path.clone());
        async move { call(ctx, &c, "PUT", &path, Some(body)).await }
    };
    let body = |a: i64, b: i64| {
        json!({"installments": [{"id": rates[0]["id"], "amount_cents": a},
                                {"id": rates[1]["id"], "amount_cents": b}]})
    };
    let code = |r: crate::common::Resp| r.body["error"]["code"].as_str().unwrap_or("").to_owned();

    // la somma deve restare il dovuto, nessuna rata sotto il pagato né a zero
    assert_eq!(code(put(body(22000, 22000)).await), "payment.invalid");
    assert_eq!(code(put(body(21000, 24000)).await), "charge.paid_beyond");
    assert_eq!(code(put(body(45000, 0)).await), "payment.invalid");
    // tutte e sole le rate vive dell'addebito
    let missing = json!({"installments": [{"id": rates[0]["id"], "amount_cents": 45000}]});
    assert_eq!(code(put(missing).await), "payment.invalid");
    let other = charge_of(bea.clone()).await["installments"][1]["id"].clone();
    let foreign = json!({"installments": [{"id": rates[0]["id"], "amount_cents": 22000},
                                          {"id": other, "amount_cents": 23000}]});
    assert_eq!(code(put(foreign).await), "payment.invalid");
    let twice = json!({"installments": [{"id": rates[0]["id"], "amount_cents": 22000},
                                        {"id": rates[0]["id"], "amount_cents": 23000}]});
    assert_eq!(code(put(twice).await), "payment.invalid");

    // chi legge soltanto non cambia le rate; un altro ente non vede l'addebito
    let carla = crate::booking_payments::reader(&ctx, &c).await;
    let r = call(&ctx, &carla, "PUT", &path, Some(body(22000, 23000))).await;
    assert_eq!(r.status, 403, "{}", r.body);
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let r = crate::common::send(
        &ctx.app,
        "PUT",
        &ctx.b,
        &path,
        Some(&bruno),
        Some(body(22000, 23000)),
    )
    .await;
    assert_eq!(r.status, 404, "{}", r.body);

    // 225 + 225 con 220 pagati diventa 220 + 230: la prima è saldata, il totale non cambia
    let r = put(body(22000, 23000)).await;
    assert_eq!(r.status, 204, "{}", r.body);
    let after = charge_of(ada.clone()).await;
    let live: Vec<(Value, Value)> = after["installments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["amount_cents"].clone(), r["paid_cents"].clone()))
        .collect();
    assert_eq!(
        live,
        [(json!(22000), json!(22000)), (json!(23000), json!(0))]
    );
    assert_eq!(after["adjustments_cents"], 0, "nessuna rettifica");
    // nell'audit, col vecchio e il nuovo importo
    let tenant = ctx.tenant(&ctx.a).await;
    let first: uuid::Uuid = rates[0]["id"].as_str().unwrap().parse().unwrap();
    let audited: Vec<(i64, i64)> = tenancy::run(tenant, async || {
        sql::query(
            "select (before ->> 'amount_cents')::bigint, (after ->> 'amount_cents')::bigint
             from audit_log where entity = 'installment' and action = 'update' and entity_id = $1",
        )
        .bind(first)
        .all()
        .await
    })
    .await
    .unwrap();
    assert!(audited.contains(&(22500, 22000)), "{audited:?}");
}

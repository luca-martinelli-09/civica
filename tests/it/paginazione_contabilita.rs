//! Elenchi a pagine della contabilità e dell'inventario: righe della pagina, totale di tutti i
//! filtrati (anche le somme della prima nota), filtri e ordini nell'API, 400 sui valori che non si
//! leggono, e l'altro ente che non vede nulla.

use crate::common::{login, send, setup};
use crate::offerte::{call, ok, person, structure};
use app::models::Payment;
use app::sql::{self, Fetch as _};
use app::tenancy;
use laravel::model::create;
use laravel::time::civil::Date;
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

async fn entity(ctx: &crate::common::Ctx, c: &str) -> Uuid {
    structure(ctx, c).await;
    ok(call(ctx, c, "GET", "/api/structure", None).await)["legal_entities"][0]["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}

#[laravel::test]
async fn prima_nota_a_pagine_coi_totali_di_tutti(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let entity = entity(&ctx, &c).await;
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cash-accounts",
        Some(json!({"legal_entity_id": entity, "kind": "cash", "name": "Cassa", "methods": ["cash"]})),
    )
    .await);
    let lia: Uuid = person(&ctx, &c, "Lia", "2010-03-01").await.parse().unwrap();
    let tenant = ctx.tenant(&ctx.a).await;
    // cinque incassi di Lia, da 10 a 50 €, uno al giorno
    tenancy::run(tenant, async || {
        for i in 1..=5_i64 {
            create!(Payment {
                legal_entity_id: entity,
                payer_person_id: Some(lia),
                method: "cash",
                amount_cents: i * 1000,
                status: "succeeded",
                received_on: format!("2026-03-0{i}").parse::<Date>().unwrap(),
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
    // e una spesa di 7 €
    let cassa =
        ok(call(&ctx, &c, "GET", "/api/cash-accounts", None).await)["accounts"][0]["id"].clone();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/expenses",
        Some(
            json!({"cash_account_id": cassa, "supplier": "Cartoleria", "description": "Carta",
                    "amount_cents": 700, "paid_on": "2026-03-06"}),
        ),
    )
    .await);

    let list = |q: &str| {
        let (ctx, c, q) = (&ctx, &c, q.to_owned());
        async move {
            call(
                ctx,
                c,
                "GET",
                &format!("/api/movements?from=2026-01-01&to=2026-12-31{q}"),
                None,
            )
            .await
        }
    };
    let first = ok(list("&per_page=2&sort=-amount").await);
    assert_eq!(field(&first, "amount_cents"), [json!(5000), json!(4000)]);
    assert_eq!(first["total"], 6);
    assert_eq!(first["per_page"], 2);
    // i totali sono di tutti i filtrati, non della pagina
    assert_eq!(first["in_cents"], 15000);
    assert_eq!(first["out_cents"], 700);
    assert_eq!(
        first["subjects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["id"].clone())
            .collect::<Vec<_>>(),
        [json!(lia.to_string())]
    );
    let last = ok(list("&per_page=2&page=3&sort=-amount").await);
    assert_eq!(field(&last, "amount_cents"), [json!(1000), json!(-700)]);
    assert_eq!(last["page"], 3);
    let past = ok(list("&per_page=2&page=9").await);
    assert!(past["items"].as_array().unwrap().is_empty());
    assert_eq!(past["total"], 6, "oltre l'ultima pagina il totale resta");
    // i filtri cambiano totale e somme
    let out = ok(list("&direction=out").await);
    assert_eq!(
        (out["total"].clone(), out["in_cents"].clone()),
        (json!(1), json!(0))
    );
    // predefinito 25 righe, massimo 200
    assert_eq!(ok(list("").await)["per_page"], 25);
    assert_eq!(ok(list("&per_page=5000").await)["per_page"], 200);
    // la ricerca: ogni parola in soggetto o descrizione, `%` è un carattere come gli altri
    let count = |v: Value| v["total"].as_i64().unwrap();
    assert_eq!(count(ok(list("&q=carta%20cartoleria").await)), 1);
    assert_eq!(count(ok(list("&q=%25").await)), 0);
    // l'origine: vuota è nessun filtro, una che non c'è è un 400
    assert_eq!(count(ok(list("&source=").await)), 6);
    assert_eq!(count(ok(list("&source=expense").await)), 1);
    for bad in [
        "&page=uno",
        "&per_page=-1",
        "&sort=importo",
        "&source=pagamento",
    ] {
        assert_eq!(list(bad).await.status, 400, "{bad}");
    }
    // il file per il commercialista ha tutte le righe, senza pagine
    let xlsx = list("&per_page=2&format=xlsx").await;
    assert_eq!(xlsx.status, 200);
    assert_eq!(
        app::tabular::read(&xlsx.raw).unwrap().len(),
        7,
        "intestazione e sei movimenti"
    );

    let b = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let r = send(
        &ctx.app,
        "GET",
        &ctx.b,
        "/api/movements?from=2026-01-01&to=2026-12-31",
        Some(&b),
        None,
    )
    .await;
    if r.status.is_success() {
        assert_eq!(r.body["total"], 0, "l'altro ente non vede i movimenti");
    }
}

#[laravel::test]
async fn estratto_conto_a_pagine_filtrato_e_ordinato(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let entity = entity(&ctx, &c).await;
    let banca: Uuid = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cash-accounts",
        Some(
            json!({"legal_entity_id": entity, "kind": "bank", "name": "Banca",
                    "methods": ["bank_transfer"]}),
        ),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let tenant = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        for (i, (day, cents, text)) in [
            ("2026-04-01", 3000, "Quota Rossi"),
            ("2026-04-02", -1200, "Commissioni"),
            ("2026-04-03", 8000, "Quota Bianchi"),
        ]
        .into_iter()
        .enumerate()
        {
            sql::query(
                "insert into bank_transaction (legal_entity_id, booked_on, amount_cents, description, fingerprint, cash_account_id)
                 values ($1, $2::date, $3, $4, $5, $6)",
            )
            .bind(entity)
            .bind(day)
            .bind(cents)
            .bind(text)
            .bind(format!("riga-{i}"))
            .bind(banca)
            .exec()
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
    let list = |q: &str| {
        let (ctx, c, q) = (&ctx, &c, q.to_owned());
        async move {
            call(
                ctx,
                c,
                "GET",
                &format!("/api/bank/transactions?cash_account_id={banca}{q}"),
                None,
            )
            .await
        }
    };
    assert_eq!(
        ok(list("&page=9").await)["total"],
        3,
        "oltre la fine il totale resta"
    );
    let page = ok(list("&per_page=2").await);
    assert_eq!(
        field(&page, "amount_cents"),
        [json!(8000), json!(-1200)],
        "dalle più recenti"
    );
    assert_eq!(
        (page["total"].clone(), page["open"].clone()),
        (json!(3), json!(3))
    );
    let amounts = |v: Value| field(&v, "amount_cents");
    assert_eq!(
        amounts(ok(list("&direction=in&sort=amount").await)),
        [json!(3000), json!(8000)]
    );
    assert_eq!(amounts(ok(list("&q=bianchi").await)), [json!(8000)]);
    assert_eq!(amounts(ok(list("&q=bianchi%20quota").await)), [json!(8000)]);
    assert_eq!(
        amounts(ok(list("&amount_min=2000&amount_max=5000").await)),
        [json!(3000)]
    );
    assert_eq!(
        amounts(ok(list("&from=2026-04-02&to=2026-04-02").await)),
        [json!(-1200)]
    );
    assert!(amounts(ok(list("&assigned=true").await)).is_empty());
    assert_eq!(ok(list("&assigned=false").await)["total"], 3);
    for bad in ["&direction=su", "&sort=t.id", "&assigned=forse"] {
        assert_eq!(list(bad).await.status, 400, "{bad}");
    }
}

#[laravel::test]
async fn scadenzario_a_pagine_coi_filtri_nell_api(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let entity = entity(&ctx, &c).await;
    let today = ctx.tenant(&ctx.a).await;
    let today: chrono::NaiveDate = tenancy::run(today, async || {
        sql::query("select (now() at time zone 'Europe/Rome')::date")
            .scalar_one()
            .await
    })
    .await
    .unwrap();
    let day = |offset: i64| (today + chrono::Duration::days(offset)).to_string();
    // due scadute e una che scade fra dieci giorni
    for (name, cents, due) in [
        ("Ada", 3000, day(-20)),
        ("Bea", 1500, day(-5)),
        ("Cleo", 4500, day(10)),
    ] {
        let who = person(&ctx, &c, name, "2000-01-01").await;
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/persons/{who}/charges"),
            Some(
                json!({"legal_entity_id": entity, "description": format!("Quota {name}"),
                        "amount_cents": cents, "revenue_nature": "specific_consideration",
                        "due_on": due}),
            ),
        )
        .await);
    }
    let list = |q: &str| {
        let (ctx, c, q) = (&ctx, &c, q.to_owned());
        async move {
            call(
                ctx,
                c,
                "GET",
                &format!("/api/installments/due?within_days=30{q}"),
                None,
            )
            .await
        }
    };
    let page = ok(list("&per_page=2").await);
    assert_eq!(page["total"], 3);
    assert_eq!(
        field(&page, "left_cents"),
        [json!(3000), json!(1500)],
        "dalla più vecchia"
    );
    assert_eq!(
        (page["late_count"].clone(), page["late_cents"].clone()),
        (json!(2), json!(4500))
    );
    let left = |v: Value| field(&v, "left_cents");
    assert_eq!(left(ok(list("&state=upcoming").await)), [json!(4500)]);
    assert_eq!(
        left(ok(list("&state=late&sort=-left").await)),
        [json!(3000), json!(1500)]
    );
    assert_eq!(
        left(ok(list("&left_min=2000&left_max=4000").await)),
        [json!(3000)]
    );
    assert_eq!(left(ok(list("&q=bea").await)), [json!(1500)]);
    assert_eq!(
        left(ok(list(&format!("&from={}", day(0))).await)),
        [json!(4500)]
    );
    assert_eq!(
        left(ok(list("&sort=-person").await)),
        [json!(4500), json!(1500), json!(3000)]
    );
    let filtered = ok(list("&state=upcoming").await);
    assert_eq!(
        filtered["late_count"], 2,
        "il riepilogo non dipende dai filtri"
    );
    for bad in ["&state=tardi", "&sort=due_date", "&escalated=forse"] {
        assert_eq!(list(bad).await.status, 400, "{bad}");
    }
}

#[laravel::test]
async fn storici_a_pagine(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let entity = entity(&ctx, &c).await;
    // le chiusure di cassa
    let closings = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/cash/closings?legal_entity_id={entity}&per_page=10"),
        None,
    )
    .await);
    assert_eq!(
        (closings["total"].clone(), closings["per_page"].clone()),
        (json!(0), json!(10))
    );
    assert!(closings["operators"].as_array().unwrap().is_empty());
    for bad in ["sort=c.id", "difference=forse", "from=ieri"] {
        let r = call(
            &ctx,
            &c,
            "GET",
            &format!("/api/cash/closings?legal_entity_id={entity}&{bad}"),
            None,
        )
        .await;
        assert_eq!(r.status, 400, "{bad}");
    }
    // esportazioni e import: lo storico ha le pagine
    let exports = ok(call(&ctx, &c, "GET", "/api/exports?per_page=5", None).await);
    assert_eq!(
        (
            exports["runs"]["total"].clone(),
            exports["runs"]["per_page"].clone()
        ),
        (json!(0), json!(5))
    );
    let imports = ok(call(&ctx, &c, "GET", "/api/imports?page=2", None).await);
    assert_eq!(
        (imports["page"].clone(), imports["total"].clone()),
        (json!(2), json!(0))
    );
    // l'inventario: righe della pagina e totale
    let assets = ok(call(&ctx, &c, "GET", "/api/assets?per_page=1", None).await);
    assert_eq!(assets["per_page"], 1);
    assert!(assets["total"].as_i64().unwrap() >= assets["items"].as_array().unwrap().len() as i64);
    let options = ok(call(&ctx, &c, "GET", "/api/asset-options", None).await);
    assert!(options["locations"].is_array());
}

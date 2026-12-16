//! I rendiconti composti dalla prima nota: modello D degli ETS, 5 per mille, raccolte fondi.

use crate::common::{Ctx, login, setup};
use crate::offers::{call, ok, structure};
use app::models::{Charge, Installment, Payment, Person};
use app::tenancy;
use laravel::model::create;
use laravel::time::civil::Date;
use serde_json::{Value, json};
use uuid::Uuid;

fn id(v: Value) -> String {
    v["id"].as_str().unwrap().to_owned()
}

/// Un ente con cassa e banca aperte al 1° gennaio 2026: cookie, entità, banca.
async fn ente(ctx: &Ctx) -> (String, String, String) {
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    structure(ctx, &c).await;
    let entity = ok(call(ctx, &c, "GET", "/api/structure", None).await)["legal_entities"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut bank = String::new();
    for (kind, methods, cents) in [
        ("cash", json!(["cash"]), 20_000),
        ("bank", json!(["bank_transfer"]), 500_000),
    ] {
        bank = id(ok(call(
            ctx,
            &c,
            "POST",
            "/api/cash-accounts",
            Some(
                json!({"legal_entity_id": entity, "kind": kind, "name": kind, "methods": methods}),
            ),
        )
        .await));
        ok(call(
            ctx,
            &c,
            "PUT",
            &format!("/api/cash-accounts/{bank}/opening"),
            Some(json!({"opening_on": "2025-01-01", "opening_cents": cents})),
        )
        .await);
    }
    (c, entity, bank)
}

/// Un incasso ripartito su un addebito per natura.
async fn incasso(ctx: &Ctx, entity: &str, day: &str, method: &str, parts: &[(&str, i64)]) -> Uuid {
    let tenant = ctx.tenant(&ctx.a).await;
    let entity: Uuid = entity.parse().unwrap();
    let day: Date = day.parse().unwrap();
    tenancy::run(tenant, async || {
        let total: i64 = parts.iter().map(|p| p.1).sum();
        let person = create!(Person::factory() { first_name: "Ada", last_name: "Neri" })
            .await?
            .id;
        let payment = create!(Payment {
            legal_entity_id: entity,
            payer_person_id: person,
            method: method,
            amount_cents: total,
            status: "succeeded",
            received_on: day,
        })
        .await?
        .id;
        for (nature, cents) in parts {
            let charge = create!(Charge {
                legal_entity_id: entity,
                person_id: person,
                source: "manual",
                description: "Prova",
                fiscal_year: day.year(),
                list_amount_cents: *cents,
                revenue_nature_code: *nature,
            })
            .await?
            .id;
            let installment = create!(Installment {
                charge_id: charge,
                seq: 1_i16,
                due_date: day,
                amount_cents: *cents,
            })
            .await?
            .id;
            laravel::db::table("payment_allocation")
                .insert(laravel::db::values! {
                    payment_id: payment, installment_id: installment, amount_cents: *cents
                })
                .await?;
        }
        Ok::<_, laravel::Error>(payment)
    })
    .await
    .unwrap()
}

/// L'importo di una voce del rendiconto, dell'anno e del precedente.
fn voce(s: &Value, code: &str) -> (i64, i64) {
    let mut sections = s["sections"].as_array().unwrap().clone();
    sections.push(s["investments"].clone());
    let line = sections
        .iter()
        .flat_map(|x| [&x["outgoing"], &x["incoming"]])
        .flat_map(|l| l.as_array().unwrap())
        .find(|l| l["code"] == code)
        .unwrap_or_else(|| panic!("manca {code}"));
    (
        line["amounts"]["cents"].as_i64().unwrap(),
        line["amounts"]["previous_cents"].as_i64().unwrap(),
    )
}

#[laravel::test]
async fn modello_d_dalla_prima_nota(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (c, entity, bank) = ente(&ctx).await;
    incasso(
        &ctx,
        &entity,
        "2025-05-01",
        "cash",
        &[("membership_fee", 1_000)],
    )
    .await;
    // un incasso di due nature va in due voci
    incasso(
        &ctx,
        &entity,
        "2026-02-10",
        "cash",
        &[("membership_fee", 3_000), ("donation", 2_000)],
    )
    .await;
    let path = format!("/api/legal-entities/{entity}/cash-statements/2026");
    let tag = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/tags",
        Some(json!({"name": "Affitto palestra", "report_line": "out.A3"})),
    )
    .await));
    let spesa = async |cents: i64, tags: Value| {
        id(ok(call(
            &ctx,
            &c,
            "POST",
            "/api/expenses",
            Some(
                json!({"cash_account_id": bank, "supplier": "Fornitore", "description": "Spesa",
                "amount_cents": cents, "paid_on": "2026-03-01", "tag_ids": tags}),
            ),
        )
        .await))
    };
    spesa(8_000, json!([tag])).await;
    let altra = spesa(500, json!([])).await;

    let s = ok(call(&ctx, &c, "GET", &path, None).await);
    assert_eq!(voce(&s, "in.A1"), (3_000, 1_000));
    assert_eq!(voce(&s, "in.A4"), (2_000, 0));
    assert_eq!(voce(&s, "out.A3"), (8_000, 0));
    assert_eq!(
        s["result"],
        json!({"cents": -3_000, "previous_cents": 1_000})
    );
    assert_eq!(s["unclassified_count"], 1);
    assert_eq!(s["unclassified_out_cents"], 500);
    assert_eq!(
        s["cash"],
        json!({"cents": 26_000, "previous_cents": 21_000})
    );
    assert_eq!(
        s["bank"],
        json!({"cents": 491_500, "previous_cents": 500_000})
    );
    assert_eq!(s["difference_cents"], 0, "il rendiconto torna coi saldi");

    // i movimenti da classificare, e quelli di una voce
    let missing = ok(call(&ctx, &c, "GET", &format!("{path}/movements"), None).await);
    assert_eq!(missing.as_array().unwrap().len(), 1);
    assert_eq!(missing[0]["source_id"], altra.as_str());
    let fees = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("{path}/movements?line=in.A1"),
        None,
    )
    .await);
    assert_eq!(fees[0]["amount_cents"], 3_000);
    assert_eq!(fees[0]["origin"], "proposed");

    // classificato e con la voce del tag cambiata: niente resta fuori
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/movements/classification",
        Some(
            json!({"movements": [{"source": "expense", "source_id": altra}], "add_tag_ids": [tag]}),
        ),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/tags/{tag}"),
        Some(json!({"name": "Affitto palestra", "report_line": "out.E3"})),
    )
    .await);
    let wrong = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/tags/{tag}"),
        Some(json!({"name": "Affitto palestra", "report_line": "out.Z9"})),
    )
    .await;
    assert_eq!(wrong.status, 400);
    ok(call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"figurative_costs_general_cents": 12_000, "secondary_note": "Sotto il 30%"})),
    )
    .await);
    let s = ok(call(&ctx, &c, "GET", &path, None).await);
    assert_eq!(voce(&s, "out.E3"), (8_500, 0));
    assert_eq!(s["unclassified_count"], 0);
    assert_eq!(s["notes"]["figurative_costs_general_cents"], 12_000);

    let years = ok(call(&ctx, &c, "GET", "/api/cash-statements", None).await);
    assert_eq!(years[0]["year"], 2026);
    assert_eq!(years[0]["in_cents"], 5_000);
    assert_eq!(years[1]["year"], 2025);

    let xlsx = call(&ctx, &c, "GET", &format!("{path}?format=xlsx"), None).await;
    assert_eq!(xlsx.status, 200);
    let rows = app::tabular::read(&xlsx.raw).unwrap();
    assert_eq!(rows[0][3], app::tabular::Cell::Text("2026".into()));
    let pdf = call(&ctx, &c, "GET", &format!("{path}?format=pdf"), None).await;
    assert!(pdf.raw.starts_with(b"%PDF"), "{:?}", pdf.body);

    // un altro ente non vede nulla
    let other = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let r = crate::common::send(&ctx.app, "GET", &ctx.b, &path, Some(&other), None).await;
    assert_eq!(r.status, 404);
}

#[laravel::test]
async fn cinque_per_mille(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (c, entity, bank) = ente(&ctx).await;
    incasso(
        &ctx,
        &entity,
        "2026-01-15",
        "bank_transfer",
        &[("five_per_thousand", 100_000)],
    )
    .await;
    let spesa = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/expenses",
        Some(
            json!({"cash_account_id": bank, "supplier": "Liuteria", "description": "Strumenti",
            "amount_cents": 90_000, "paid_on": "2026-06-01"}),
        ),
    )
    .await));
    let list = ok(call(&ctx, &c, "GET", "/api/five-per-thousand-statements", None).await);
    assert_eq!(list["receipts"][0]["amount_cents"], 100_000);
    assert_eq!(list["statements"], json!([]));

    let path = format!("/api/legal-entities/{entity}/five-per-thousand-statements/2024");
    let body = |cents: i64, set_aside: i64| {
        json!({"received_on": "2026-01-15", "received_cents": 100_000, "representative": "Ada Neri",
            "representative_tax_code": "", "set_aside_cents": set_aside, "presentation": "Chi siamo",
            "report": "Cosa abbiamo fatto",
            "items": [{"source": "expense", "source_id": spesa, "line": "3", "amount_cents": cents,
                       "set_aside": false}]})
    };
    // non più della spesa, né più di quanto ricevuto
    for (cents, aside) in [(95_000, 0), (90_000, 20_000)] {
        assert_eq!(
            call(&ctx, &c, "PUT", &path, Some(body(cents, aside)))
                .await
                .status,
            400
        );
    }
    ok(call(&ctx, &c, "PUT", &path, Some(body(70_000, 20_000))).await);
    let s = ok(call(&ctx, &c, "GET", &path, None).await);
    assert_eq!(s["total_cents"], 90_000);
    assert_eq!(s["remaining_cents"], 10_000);
    assert_eq!(s["due_on"], "2027-01-15");
    assert_eq!(s["items"][0]["counterpart"], "Liuteria");
    let line = |s: &Value, code: &str| {
        s["lines"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["code"] == code)
            .unwrap()["cents"]
            .clone()
    };
    assert_eq!(line(&s, "3"), 70_000);
    assert_eq!(line(&s, "5"), 20_000);
    let pdf = call(&ctx, &c, "GET", &format!("{path}?format=pdf"), None).await;
    assert!(pdf.raw.starts_with(b"%PDF"), "{:?}", pdf.body);
    let xlsx = call(&ctx, &c, "GET", &format!("{path}?format=xlsx"), None).await;
    assert_eq!(app::tabular::read(&xlsx.raw).unwrap().len(), 2);
    ok(call(&ctx, &c, "DELETE", &path, None).await);
    assert_eq!(call(&ctx, &c, "GET", &path, None).await.status, 404);
}

#[laravel::test]
async fn raccolta_fondi(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (c, entity, bank) = ente(&ctx).await;
    let centro = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cost-centers",
        Some(json!({"kind": "fundraising", "name": "Sagra 2026"})),
    )
    .await));
    let dono = incasso(&ctx, &entity, "2026-06-10", "cash", &[("donation", 40_000)]).await;
    let spesa = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/expenses",
        Some(
            json!({"cash_account_id": bank, "supplier": "Tipografia", "description": "Volantini",
            "amount_cents": 5_000, "paid_on": "2026-06-01", "cost_center_id": centro}),
        ),
    )
    .await));
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/movements/classification",
        Some(
            json!({"movements": [{"source": "payment", "source_id": dono}], "add_tag_ids": [],
            "cost_center_id": centro}),
        ),
    )
    .await);
    let path = format!("/api/legal-entities/{entity}/fundraising-statements/{centro}");
    let s = ok(call(&ctx, &c, "GET", &path, None).await);
    let line = |s: &Value, code: &str| {
        s["lines"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["code"] == code)
            .unwrap()["cents"]
            .clone()
    };
    assert_eq!(line(&s, "a1"), 40_000);
    assert_eq!(line(&s, "b7"), 5_000);
    assert_eq!(s["cash_in_cents"], 40_000);
    ok(call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"occasion": "Festa del patrono", "event_name": "Sagra", "from": "2026-06-01",
            "to": "2026-06-15", "in_kind_cents": 1_000, "report": "Com'è andata", "purpose": "Borse di studio",
            "items": [{"source": "expense", "source_id": spesa, "line": "b4"}]})),
    )
    .await);
    let s = ok(call(&ctx, &c, "GET", &path, None).await);
    assert_eq!(line(&s, "b4"), 5_000);
    assert_eq!(line(&s, "b7"), 0);
    assert_eq!(s["in_cents"], 41_000);
    assert_eq!(s["result_cents"], 36_000);
    let list = ok(call(&ctx, &c, "GET", "/api/fundraising-statements", None).await);
    assert_eq!(list[0]["in_cents"], 40_000);
    let pdf = call(&ctx, &c, "GET", &format!("{path}?format=pdf"), None).await;
    assert!(pdf.raw.starts_with(b"%PDF"), "{:?}", pdf.body);
    // nel modello D va fra le raccolte occasionali
    let d = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/legal-entities/{entity}/cash-statements/2026"),
        None,
    )
    .await);
    assert_eq!(voce(&d, "in.C2").0, 40_000);
    assert_eq!(voce(&d, "out.C2").0, 5_000);
}

#[laravel::test]
async fn ogni_esercizio_elencato_si_apre(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (c, entity, _) = ente(&ctx).await;
    // gli incassi importati possono avere date molto vecchie, anche sbagliate
    for day in ["1960-05-01", "2000-05-01"] {
        incasso(&ctx, &entity, day, "cash", &[("membership_fee", 1_000)]).await;
    }
    let years = ok(call(&ctx, &c, "GET", "/api/cash-statements", None).await);
    let years: Vec<_> = years
        .as_array()
        .unwrap()
        .iter()
        .map(|y| y["year"].as_i64().unwrap())
        .collect();
    assert_eq!(years, [2000, 1960]);
    for year in years {
        let path = format!("/api/legal-entities/{entity}/cash-statements/{year}");
        let s = ok(call(&ctx, &c, "GET", &path, None).await);
        assert_eq!(voce(&s, "in.A1"), (1_000, 0));
        let fees = format!("{path}/movements?line=in.A1");
        let fees = ok(call(&ctx, &c, "GET", &fees, None).await);
        assert_eq!(fees.as_array().unwrap().len(), 1);
    }
    for year in [-1, 9999] {
        let path = format!("/api/legal-entities/{entity}/cash-statements/{year}");
        assert_eq!(call(&ctx, &c, "GET", &path, None).await.status, 400);
    }
}

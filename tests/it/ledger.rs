//! Contabilità per cassa: i saldi dei conti tornano con l'estratto (apertura, incassi, rimborsi,
//! spese, giroconti, movimenti a mano) e il commercialista riceve l'Excel filtrato per tag e
//! centro di costo.

use crate::common::{login, setup};
use crate::offers::{call, ok, structure};
use app::models::{Payment, Refund};
use app::tenancy;
use laravel::model::create;
use laravel::time::civil::Date;
use serde_json::{Value, json};

#[laravel::test]
async fn saldi_come_l_estratto_ed_excel_filtrato(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let (_unit, _) = structure(&ctx, &c).await;
    let entity: String = ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"]
        [0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let account = |name: &'static str, kind: &'static str, methods: Value| {
        let (ctx, c, entity) = (&ctx, &c, &entity);
        async move {
            id(ok(call(
                ctx,
                c,
                "POST",
                "/api/cash-accounts",
                Some(json!({"legal_entity_id": entity,
                "kind": kind, "name": name, "methods": methods})),
            )
            .await))
        }
    };
    let cassa = account("Cassa", "cash", json!(["cash"])).await;
    let banca = account("Banca", "bank", json!(["bank_transfer", "card", "pos"])).await;
    for (a, cents) in [(&cassa, 20000), (&banca, 500000)] {
        ok(call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/cash-accounts/{a}/opening"),
            Some(json!({"opening_on": "2026-01-01", "opening_cents": cents})),
        )
        .await);
    }

    // incassi e un rimborso registrati come li registra lo sportello
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let contanti = tenancy::run(tenant, async || {
        let pay = async |method: &'static str, cents: i64, on: &'static str| {
            create!(Payment {
                legal_entity_id: entity.parse::<uuid::Uuid>().unwrap(),
                method: method,
                amount_cents: cents,
                status: "succeeded",
                received_on: on.parse::<Date>().unwrap(),
            })
            .await
        };
        let contanti = pay("cash", 5000, "2026-02-10").await?;
        pay("bank_transfer", 12000, "2026-02-12").await?;
        // un assegno: nessun conto lo dichiara
        pay("check", 3000, "2026-02-15").await?;
        create!(Refund {
            payment_id: contanti.id,
            amount_cents: 1000,
            refunded_on: "2026-02-20".parse::<Date>().unwrap(),
            reason: "Ritiro",
            method: "cash",
        })
        .await?;
        Ok::<_, laravel::Error>(contanti.id)
    })
    .await
    .unwrap();

    let tag = |name: &'static str, line: Option<&'static str>| {
        let (ctx, c) = (&ctx, &c);
        async move {
            id(ok(call(
                ctx,
                c,
                "POST",
                "/api/tags",
                Some(json!({"name": name, "report_line": line})),
            )
            .await))
        }
    };
    let sagra = tag("Sagra 2026", Some("C1 Raccolte fondi abituali")).await;
    let musica = tag("Scuola di musica", None).await;
    let centro = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cost-centers",
        Some(json!({"kind": "fundraising", "name": "Raccolta Sagra 2026"})),
    )
    .await));

    let spesa = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/expenses",
        Some(json!({"cash_account_id": banca,
        "supplier": "Liuteria Rossi", "description": "Corde per violini", "amount_cents": 8000,
        "paid_on": "2026-03-01", "cost_center_id": centro, "tag_ids": [musica]})),
    )
    .await));
    let pdf = b"%PDF-1.4 fattura".to_vec();
    let r = crate::common::send_raw(
        &ctx.app,
        "PUT",
        &ctx.a,
        &format!("/api/expenses/{spesa}/attachment?name=fattura.pdf"),
        Some(&c),
        pdf.clone(),
    )
    .await;
    assert_eq!(r.status, 204);
    let got = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/expenses/{spesa}/attachment"),
        None,
    )
    .await;
    assert_eq!(got.raw, pdf);
    // sostituito: resta un file solo, l'ultimo
    let tenant = ctx.tenant(&ctx.a).await;
    let old_path: String = app::tenancy::run(tenant, async || {
        use app::sql::Fetch as _;
        app::sql::query("select path from media where model_id = $1::uuid")
            .bind(&spesa)
            .scalar_one()
            .await
    })
    .await
    .unwrap();
    let second = b"%PDF-1.4 nota".to_vec();
    let r = crate::common::send_raw(
        &ctx.app,
        "PUT",
        &ctx.a,
        &format!("/api/expenses/{spesa}/attachment?name=nota.pdf"),
        Some(&c),
        second.clone(),
    )
    .await;
    assert_eq!(r.status, 204);
    let got = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/expenses/{spesa}/attachment"),
        None,
    )
    .await;
    assert_eq!(got.raw, second);
    assert!(!laravel::storage::exists(&old_path).await.unwrap());
    let rows: i64 = app::tenancy::run(tenant, async || {
        use app::sql::Fetch as _;
        app::sql::query("select count(*) from media where model_id = $1::uuid")
            .bind(&spesa)
            .scalar_one()
            .await
    })
    .await
    .unwrap();
    assert_eq!(rows, 1);

    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cash-transfers",
        Some(json!({"from_cash_account_id": cassa,
        "to_cash_account_id": banca, "amount_cents": 15000, "transferred_on": "2026-03-05",
        "note": "Versamento contanti"})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cash-entries",
        Some(json!({"cash_account_id": banca,
        "entry_date": "2026-03-31", "amount_cents": -250, "description": "Spese di tenuta conto"})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/movements/classification",
        Some(json!({
        "movements": [{"source": "payment", "source_id": contanti}],
        "add_tag_ids": [sagra], "cost_center_id": centro})),
    )
    .await);

    // saldi al 31 marzo: cassa 200 + 50 - 10 - 150; banca 5000 + 120 - 80 + 150 - 2,50
    let balances = ok(call(&ctx, &c, "GET", "/api/cash-accounts?on=2026-03-31", None).await);
    let balance = |a: &str| {
        balances["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == a)
            .unwrap()["balance_cents"]
            .as_i64()
            .unwrap()
    };
    assert_eq!(balance(&cassa), 9000);
    assert_eq!(balance(&banca), 518750);
    assert_eq!(balances["unassigned"], 1, "l'assegno non ha un conto");
    // prima del giroconto la cassa aveva ancora i contanti
    let early = ok(call(&ctx, &c, "GET", "/api/cash-accounts?on=2026-03-04", None).await);
    assert_eq!(
        early["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == cassa.as_str())
            .unwrap()["balance_cents"],
        24000
    );

    // filtri per tag e per centro di costo
    let by_tag = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/movements?from=2026-01-01&to=2026-12-31&tag_id={sagra}"),
        None,
    )
    .await)["items"]
        .clone();
    assert_eq!(by_tag.as_array().unwrap().len(), 1);
    assert_eq!(by_tag[0]["amount_cents"], 5000);
    assert_eq!(by_tag[0]["report_lines"], "C1 Raccolte fondi abituali");
    let by_center = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/movements?from=2026-01-01&to=2026-12-31&cost_center_id={centro}"),
        None,
    )
    .await)["items"]
        .clone();
    let mut amounts: Vec<i64> = by_center
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["amount_cents"].as_i64().unwrap())
        .collect();
    amounts.sort();
    assert_eq!(amounts, [-8000, 5000]);
    let all = ok(call(
        &ctx,
        &c,
        "GET",
        "/api/movements?from=2026-01-01&to=2026-12-31",
        None,
    )
    .await)["items"]
        .clone();
    let transfers = all
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["transfer"] == true)
        .count();
    assert_eq!(transfers, 2, "il giroconto ha due righe");
    // il metodo dell'incasso: in ogni riga che ne ha uno, e come filtro
    let paid: Vec<&Value> = all
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["source"] == "payment")
        .collect();
    assert!(
        !paid.is_empty() && paid.iter().all(|m| m["method"].is_string()),
        "{paid:?}"
    );
    let method = paid[0]["method"].as_str().unwrap().to_owned();
    let only = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/movements?from=2026-01-01&to=2026-12-31&method={method}"),
        None,
    )
    .await)["items"]
        .clone();
    assert!(
        !only.as_array().unwrap().is_empty()
            && only
                .as_array()
                .unwrap()
                .iter()
                .all(|m| m["method"] == method.as_str())
    );

    // l'Excel per il commercialista
    let xlsx = call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/movements?from=2026-01-01&to=2026-12-31&cost_center_id={centro}&format=xlsx"
        ),
        None,
    )
    .await;
    assert_eq!(xlsx.status, 200);
    let rows = app::tabular::read(&xlsx.raw).unwrap();
    assert_eq!(rows.len(), 3, "intestazione e due movimenti");

    // un tag tolto in blocco
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/movements/classification",
        Some(json!({
        "movements": [{"source": "payment", "source_id": contanti}], "remove_tag_ids": [sagra]})),
    )
    .await);
    let by_tag = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/movements?tag_id={sagra}"),
        None,
    )
    .await)["items"]
        .clone();
    assert!(by_tag.as_array().unwrap().is_empty());

    // gli incassi del periodo, con le azioni come nella scheda
    let payments = ok(call(
        &ctx,
        &c,
        "GET",
        "/api/payments?from=2026-02-01&to=2026-02-28",
        None,
    )
    .await);
    let payments = payments.as_array().unwrap();
    assert_eq!(payments.len(), 3);
    let assegno = payments.iter().find(|p| p["method"] == "check").unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(payments.iter().all(|p| p["can_void"].is_boolean()));

    // il conto si assegna a un incasso, non a una spesa
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/movements/classification",
        Some(json!({"movements": [{"source": "expense", "source_id": spesa}], "cash_account_id": cassa})),
    )
    .await;
    assert_eq!(r.status, 400);
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/movements/classification",
        Some(json!({"movements": [{"source": "payment", "source_id": assegno}], "cash_account_id": banca})),
    )
    .await);
    let balances = ok(call(&ctx, &c, "GET", "/api/cash-accounts?on=2026-03-31", None).await);
    assert_eq!(balances["unassigned"], 0, "l'assegno ora è sulla banca");

    // le ricevute in uno zip: senza servizio PDF nei test la richiesta è valida ma non si compone
    let r = call(
        &ctx,
        &c,
        "GET",
        "/api/fiscal-documents/archive?ids=non-un-id",
        None,
    )
    .await;
    assert_eq!(r.status, 400);
}

/// Un filtro che non si legge è un 400, non un filtro tolto: altrimenti l'elenco (o l'export)
/// conterrebbe tutta la prima nota invece del periodo chiesto.
#[laravel::test]
async fn filtro_non_valido_e_un_errore(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    for path in [
        "/api/movements?from=2026-1-5&to=2026-01-31",
        "/api/movements?cash_account_id=abc",
    ] {
        let r = call(&ctx, &c, "GET", path, None).await;
        assert_eq!(r.status, axum::http::StatusCode::BAD_REQUEST, "{path}");
        assert_eq!(r.body["error"]["code"], "request.invalid", "{path}");
    }
    let r = call(
        &ctx,
        &c,
        "GET",
        "/api/movements?from=2026-01-05&to=2026-01-31",
        None,
    )
    .await;
    assert_eq!(r.status, axum::http::StatusCode::OK);
}

/// Spese, movimenti a mano e giroconti si correggono e si tolgono, anche quando la banca li ha
/// riconciliati (la riga si scollega); un addebito fatto a mano si annulla solo senza incassi sopra. Ogni passo resta
/// nel registro delle modifiche, e l'altro ente non vede nulla.
#[laravel::test]
async fn correzioni_della_prima_nota_e_annullo_addebiti(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    structure(&ctx, &c).await;
    let entity = ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let banca = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cash-accounts",
        Some(
            json!({"legal_entity_id": entity, "kind": "bank", "name": "Banca",
            "methods": ["bank_transfer"]}),
        ),
    )
    .await));
    let cassa = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cash-accounts",
        Some(json!({"legal_entity_id": entity, "kind": "cash", "name": "Cassa", "methods": ["cash"]})),
    )
    .await));
    let movement = |source: &'static str, sid: String| {
        let (ctx, c) = (&ctx, &c);
        async move {
            ok(call(
                ctx,
                c,
                "GET",
                &format!("/api/movements?source={source}&source_id={sid}"),
                None,
            )
            .await)["items"]
                .clone()
        }
    };

    // una spesa corretta: importo, conto e tag nuovi
    let tag = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/tags",
        Some(json!({"name": "Sede", "report_line": null})),
    )
    .await));
    let expense = json!({"cash_account_id": banca, "supplier": "Ferramenta", "description": "Viti",
        "amount_cents": 1200, "paid_on": "2026-03-01", "cost_center_id": null, "tag_ids": []});
    let spesa = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/expenses",
        Some(expense.clone()),
    )
    .await));
    let mut changed = expense.clone();
    changed["amount_cents"] = json!(1500);
    changed["cash_account_id"] = json!(cassa);
    changed["tag_ids"] = json!([tag]);
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/expenses/{spesa}"),
        Some(changed),
    )
    .await;
    assert_eq!(r.status, 204);
    let m = movement("expense", spesa.clone()).await;
    assert_eq!(m.as_array().unwrap().len(), 1);
    assert_eq!(m[0]["amount_cents"], -1500);
    assert_eq!(m[0]["cash_account_id"], cassa.as_str());
    assert_eq!(m[0]["tags"], json!(["Sede"]));

    // un movimento a mano corretto e poi tolto
    let entry = json!({"cash_account_id": banca, "entry_date": "2026-03-31", "amount_cents": -250,
        "description": "Spese di tenuta conto", "cost_center_id": null, "tag_ids": [tag]});
    let voce = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cash-entries",
        Some(entry.clone()),
    )
    .await));
    let mut changed = entry.clone();
    changed["amount_cents"] = json!(-300);
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/cash-entries/{voce}"),
        Some(changed),
    )
    .await;
    assert_eq!(r.status, 204);
    assert_eq!(
        movement("cash_entry", voce.clone()).await[0]["amount_cents"],
        -300
    );
    let r = call(
        &ctx,
        &c,
        "DELETE",
        &format!("/api/cash-entries/{voce}"),
        None,
    )
    .await;
    assert_eq!(r.status, 204);
    assert!(
        movement("cash_entry", voce.clone())
            .await
            .as_array()
            .unwrap()
            .is_empty()
    );

    // la banca riconcilia la spesa
    let tenant = ctx.tenant(&ctx.a).await;
    app::tenancy::run(tenant, async || {
        use app::sql::Fetch as _;
        app::sql::query(
            "insert into bank_transaction (legal_entity_id, booked_on, amount_cents, description,
                 fingerprint, cash_account_id, expense_id)
             values ($1::uuid, '2026-03-02', -1500, 'Ferramenta', 'fp-1', $2::uuid, $3::uuid)",
        )
        .bind(&entity)
        .bind(&cassa)
        .bind(&spesa)
        .exec()
        .await
    })
    .await
    .unwrap();
    // correggerla la scollega dalla riga della banca, che torna da abbinare
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/expenses/{spesa}"),
        Some(expense),
    )
    .await;
    assert_eq!(r.status, 204);
    let linked: i64 = app::tenancy::run(tenant, async || {
        use app::sql::Fetch as _;
        app::sql::query("select count(*) from bank_transaction where expense_id is not null")
            .scalar_one()
            .await
    })
    .await
    .unwrap();
    assert_eq!(linked, 0);
    let r = call(&ctx, &c, "DELETE", &format!("/api/expenses/{spesa}"), None).await;
    assert_eq!(r.status, 204);

    // un giroconto sbagliato si toglie
    let giro = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cash-transfers",
        Some(
            json!({"from_cash_account_id": cassa, "to_cash_account_id": banca,
            "amount_cents": 5000, "transferred_on": "2026-03-05", "note": null}),
        ),
    )
    .await));
    let r = call(
        &ctx,
        &c,
        "DELETE",
        &format!("/api/cash-transfers/{giro}"),
        None,
    )
    .await;
    assert_eq!(r.status, 204);

    // un addebito a mano si annulla; con un incasso sopra no
    let mario = crate::offers::person(&ctx, &c, "Mario", "1980-01-01").await;
    let charge = |description: &'static str| {
        let (ctx, c, entity, mario) = (&ctx, &c, &entity, &mario);
        async move {
            ok(call(
                ctx,
                c,
                "POST",
                &format!("/api/persons/{mario}/charges"),
                Some(
                    json!({"legal_entity_id": entity, "description": description,
                    "amount_cents": 3000, "revenue_category": null,
                    "revenue_nature": "specific_consideration", "due_on": "2026-04-01"}),
                ),
            )
            .await);
        }
    };
    charge("Maglietta").await;
    charge("Borraccia").await;
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{mario}/charges"),
        None,
    )
    .await);
    let find = |d: &str| {
        charges
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["description"] == d)
            .unwrap()
            .clone()
    };
    let (maglietta, borraccia) = (find("Maglietta"), find("Borraccia"));
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(
            json!({"payer_person_id": mario, "payer_organization_id": null, "method": "cash",
            "amount_cents": 1000, "received_on": "2026-04-01", "note": null,
            "installment_ids": [borraccia["installments"][0]["id"]], "issue_receipt": false}),
        ),
    )
    .await);
    let cancel = |charge: &Value| {
        let (ctx, c, cid) = (&ctx, &c, charge["id"].as_str().unwrap().to_owned());
        async move {
            call(
                ctx,
                c,
                "POST",
                &format!("/api/charges/{cid}/cancellation"),
                Some(json!({"reason": "Errore"})),
            )
            .await
        }
    };
    assert_eq!(cancel(&maglietta).await.status, 204);
    let r = cancel(&maglietta).await;
    assert_eq!(r.status, 400);
    assert_eq!(r.body["error"]["code"], "payment.invalid");
    let r = cancel(&borraccia).await;
    assert_eq!(r.status, 400);
    assert!(
        r.body["error"]["detail"]
            .as_str()
            .unwrap()
            .contains("incassi")
    );
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{mario}/charges"),
        None,
    )
    .await);
    let maglietta = charges
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["description"] == "Maglietta")
        .unwrap();
    assert_eq!(maglietta["cancelled"], true);
    assert_eq!(maglietta["installments"][0]["cancelled"], true);

    // il registro tiene le correzioni
    let audited: Vec<(String, String)> = app::tenancy::run(tenant, async || {
        use app::sql::Fetch as _;
        app::sql::query(
            "select action, entity from audit_log
             where entity in ('expense', 'cash_entry', 'cash_transfer', 'charge')
               and action in ('update', 'delete') order by id",
        )
        .all()
        .await
    })
    .await
    .unwrap();
    for wanted in [
        ("update", "expense"),
        ("update", "cash_entry"),
        ("delete", "cash_entry"),
        ("delete", "cash_transfer"),
        ("update", "charge"),
    ] {
        assert!(
            audited
                .iter()
                .any(|(a, e)| (a.as_str(), e.as_str()) == wanted),
            "{wanted:?} in {audited:?}"
        );
    }

    // gli elenchi di fatture e preventivi rispondono anche vuoti
    assert!(ok(call(&ctx, &c, "GET", "/api/invoices", None).await).is_array());
    assert!(ok(call(&ctx, &c, "GET", "/api/estimates", None).await).is_array());

    // senza `ledger.manage` niente correzioni; dall'altro ente la spesa non esiste
    let senza = crate::members::limited(&ctx, &c, "cassiere", &["payment.record"]).await;
    let r = call(
        &ctx,
        &senza,
        "DELETE",
        &format!("/api/expenses/{spesa}"),
        None,
    )
    .await;
    assert_eq!(r.status, 403);
    let altro = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let r = crate::common::send(
        &ctx.app,
        "DELETE",
        &ctx.b,
        &format!("/api/expenses/{spesa}"),
        Some(&altro),
        None,
    )
    .await;
    assert_eq!(r.status, 404);
}

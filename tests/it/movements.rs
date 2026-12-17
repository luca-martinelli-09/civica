//! Movimenti della prima nota corretti e tolti senza blocchi: la riga della banca si scollega,
//! la ricevuta resta, le rate tornano aperte, la quota tolta ricalcola il socio; ogni passo nel
//! registro delle modifiche, permessi e altro ente rispettati.

use crate::common::{login, send, setup};
use crate::offers::{call, ok, structure};
use app::sql::Fetch as _;
use serde_json::{Value, json};

#[laravel::test]
async fn incassi_corretti_e_tolti_dalla_prima_nota(app: laravel::Application) {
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
    let account = |kind: &'static str, name: &'static str, method: &'static str| {
        let (ctx, c, entity) = (&ctx, &c, &entity);
        async move {
            ok(call(
                ctx,
                c,
                "POST",
                "/api/cash-accounts",
                Some(json!({"legal_entity_id": entity, "kind": kind, "name": name, "methods": [method]})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let banca = account("bank", "Banca", "bank_transfer").await;
    let cassa = account("cash", "Cassa", "cash").await;
    let tenant = ctx.tenant(&ctx.a).await;
    let sql_i64 = |sql: &'static str| async move {
        app::tenancy::run(tenant, async || {
            app::sql::query(sql).scalar_one::<i64>().await
        })
        .await
        .unwrap()
    };

    // un incasso di un addebito, con la ricevuta, abbinato a una riga della banca
    let mario = crate::offers::person(&ctx, &c, "Mario", "1980-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{mario}/charges"),
        Some(json!({"legal_entity_id": entity, "description": "Maglietta", "amount_cents": 3000,
            "revenue_category": null, "revenue_nature": "specific_consideration", "due_on": "2026-04-01"})),
    )
    .await);
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{mario}/charges"),
        None,
    )
    .await);
    let installment = charges[0]["installments"][0]["id"].clone();
    let paid = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": mario, "payer_organization_id": null, "method": "bank_transfer",
            "amount_cents": 3000, "received_on": "2026-04-01", "note": null,
            "installment_ids": [installment], "issue_receipt": true})),
    )
    .await);
    let payment = id(paid);
    app::tenancy::run(tenant, async || {
        app::sql::query(
            "insert into bank_transaction (legal_entity_id, booked_on, amount_cents, description,
                 fingerprint, cash_account_id, payment_id, matched_at)
             values ($1::uuid, '2026-04-02', 3000, 'Bonifico Mario', 'fp-1', $2::uuid, $3::uuid, now())",
        )
        .bind(&entity)
        .bind(&banca)
        .bind(&payment)
        .exec()
        .await
    })
    .await
    .unwrap();

    // prima di correggere: la riga della banca, la ricevuta, l'addebito pagato
    let pay_ref = json!({"source": "payment", "source_id": payment});
    let impact = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/movements/impact",
        Some(json!({"movements": [pay_ref]})),
    )
    .await);
    assert_eq!(impact[0]["bank_booked_on"], "2026-04-02", "{impact}");
    assert_eq!(impact[0]["documents"].as_array().unwrap().len(), 1);
    assert_eq!(impact[0]["charges"], 1);

    // importo e conto corretti: si scollega dalla banca, la rata torna aperta per la differenza
    let path = format!("/api/movements/payment/{payment}");
    let edited = ok(call(
        &ctx,
        &c,
        "PATCH",
        &path,
        Some(json!({"amount_cents": 2000, "cash_account_id": cassa, "method": "cash"})),
    )
    .await);
    assert_eq!(edited["bank_booked_on"], "2026-04-02");
    assert_eq!(edited["documents"].as_array().unwrap().len(), 1);
    assert_eq!(
        sql_i64("select count(*) from bank_transaction where payment_id is not null").await,
        0
    );
    let mv = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/movements?source=payment&source_id={payment}"),
        None,
    )
    .await)["items"]
        .clone();
    assert_eq!(mv[0]["amount_cents"], 2000);
    assert_eq!(mv[0]["cash_account_id"], cassa.as_str());
    assert_eq!(
        sql_i64("select open_cents::bigint from installment_status").await,
        1000
    );
    // il registro ha il prima e il dopo
    assert_eq!(
        sql_i64(
            "select count(*) from audit_log where entity = 'payment' and action = 'update'
               and before ->> 'amount_cents' = '3000' and after ->> 'amount_cents' = '2000'"
        )
        .await,
        1
    );

    // i compensi si correggono da Collaboratori
    let r = call(
        &ctx,
        &c,
        "PATCH",
        "/api/movements/compensation/00000000-0000-0000-0000-000000000001",
        Some(json!({"day": "2026-04-03"})),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "ledger.invalid");
    let entry = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cash-entries",
        Some(
            json!({"cash_account_id": banca, "entry_date": "2026-04-05", "amount_cents": -250,
            "description": "Spese di tenuta conto", "cost_center_id": null, "tag_ids": []}),
        ),
    )
    .await);
    let voce = id(entry);
    let giro = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cash-transfers",
        Some(
            json!({"from_cash_account_id": cassa, "to_cash_account_id": banca,
            "amount_cents": 5000, "transferred_on": "2026-04-05", "note": null}),
        ),
    )
    .await));
    // il conto in blocco: incasso e movimento a mano sì, il giroconto no
    let outcomes: Vec<u16> = {
        let mut out = Vec::new();
        for (source, sid) in [
            ("payment", &payment),
            ("cash_entry", &voce),
            ("cash_transfer", &giro),
        ] {
            let r = call(
                &ctx,
                &c,
                "PATCH",
                &format!("/api/movements/{source}/{sid}"),
                Some(json!({"cash_account_id": banca})),
            )
            .await;
            out.push(r.status.as_u16());
        }
        out
    };
    assert_eq!(outcomes, [200, 200, 400]);
    // e la data, anche del giroconto
    let r = call(
        &ctx,
        &c,
        "PATCH",
        &format!("/api/movements/cash_transfer/{giro}"),
        Some(json!({"day": "2026-04-06", "amount_cents": 4000})),
    )
    .await;
    assert_eq!(r.status, 200);
    let mv = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/movements?source=cash_transfer&source_id={giro}"),
        None,
    )
    .await)["items"]
        .clone();
    assert!(
        mv.as_array()
            .unwrap()
            .iter()
            .all(|m| m["day"] == "2026-04-06" && m["amount_cents"].as_i64().unwrap().abs() == 4000)
    );

    // permessi e altro ente
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let foreign = send(&ctx.app, "DELETE", &ctx.b, &path, Some(&bruno), None).await;
    assert_eq!(foreign.status, 404);
    let bookkeeper = crate::members::limited(&ctx, &c, "contabile", &["ledger.manage"]).await;
    let r = call(&ctx, &bookkeeper, "DELETE", &path, None).await;
    assert_eq!(r.status, 403);
    let r = call(
        &ctx,
        &bookkeeper,
        "PATCH",
        &format!("/api/movements/cash_entry/{voce}"),
        Some(json!({"description": "Commissioni"})),
    )
    .await;
    assert_eq!(r.status, 200);

    // tolto: l'incasso esce dalla prima nota, la rata torna da pagare, la ricevuta resta
    let removed = ok(call(&ctx, &c, "DELETE", &path, None).await);
    assert_eq!(removed["charges"], 1);
    let mv = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/movements?source=payment&source_id={payment}"),
        None,
    )
    .await)["items"]
        .clone();
    assert!(mv.as_array().unwrap().is_empty());
    assert_eq!(
        sql_i64("select open_cents::bigint from installment_status").await,
        3000
    );
    assert_eq!(
        sql_i64("select count(*) from fiscal_document where kind = 'receipt'").await,
        1
    );
    // l'addebito senza incassi validi ora si può annullare
    let charge = charges[0]["id"].as_str().unwrap().to_owned();
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/charges/{charge}/cancellation"),
        Some(json!({"reason": "Errore"})),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    assert_eq!(
        sql_i64("select count(*) from audit_log where entity = 'payment' and after ->> 'status' = 'cancelled'")
            .await,
        1
    );

    // Scollega in Banca: la riga torna da abbinare, il movimento resta
    app::tenancy::run(tenant, async || {
        app::sql::query(
            "insert into bank_transaction (legal_entity_id, booked_on, amount_cents, description,
                 fingerprint, cash_account_id, cash_entry_id, matched_at)
             values ($1::uuid, '2026-04-05', -250, 'Spese', 'fp-2', $2::uuid, $3::uuid, now())",
        )
        .bind(&entity)
        .bind(&banca)
        .bind(&voce)
        .exec()
        .await
    })
    .await
    .unwrap();
    let row: String = app::tenancy::run(tenant, async || {
        app::sql::query("select id::text from bank_transaction where fingerprint = 'fp-2'")
            .scalar_one()
            .await
    })
    .await
    .unwrap();
    let unmatch = format!("/api/bank/transactions/{row}/match");
    assert_eq!(call(&ctx, &c, "DELETE", &unmatch, None).await.status, 204);
    let again = call(&ctx, &c, "DELETE", &unmatch, None).await;
    assert_eq!(again.body["error"]["code"], "payment.invalid");
    assert_eq!(
        sql_i64("select count(*) from cash_entry").await,
        1,
        "il movimento a mano resta"
    );
}

/// L'incasso della quota tolto dalla prima nota: l'addebito torna aperto, l'anno di tessera che
/// aveva dato sparisce e lo stato del socio si ricalcola.
#[laravel::test]
async fn quota_tolta_ricalcola_il_socio(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let entity = id(ok(call(&ctx, &c, "POST", "/api/legal-entities", Some(json!({"code": "banda",
        "name": "Banda APS", "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1}))).await));
    let socio = id(ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "rollover_day": "10-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": "board_resolution", "fee_cents": 500}))).await));
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/legal-entities/{entity}/membership-status-rules"),
        Some(json!({"rules": crate::members::rules(3), "preview": false})),
    )
    .await);
    let leo = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Sole"})),
    )
    .await));
    let member = id(ok(call(&ctx, &c, "POST", "/api/memberships", Some(json!({"legal_entity_id": entity,
        "party_id": leo, "membership_type_id": socio, "category": "ordinario", "admitted_on": "2020-01-10",
        "admission_ref": "Delibera 1/2020"}))).await));
    let tenant = ctx.tenant(&ctx.a).await;
    let today = app::tenancy::run(tenant, async || app::tenancy::today().await)
        .await
        .unwrap();
    let paid = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/memberships/{member}/fees"),
        Some(
            json!({"paid_on": today.to_string(), "amount_cents": 500, "method": "cash",
            "issue_receipt": false}),
        ),
    )
    .await);
    let payment = paid["payment_id"].as_str().unwrap().to_owned();
    let detail = format!("/api/memberships/{member}");
    assert_eq!(
        ok(call(&ctx, &c, "GET", &detail, None).await)["member"]["status_code"],
        "current"
    );

    ok(call(
        &ctx,
        &c,
        "DELETE",
        &format!("/api/movements/payment/{payment}"),
        None,
    )
    .await);
    let d = ok(call(&ctx, &c, "GET", &detail, None).await);
    assert_ne!(d["member"]["status_code"], "current", "{d}");
    assert!(
        d["periods"].as_array().unwrap().is_empty(),
        "l'anno pagato sparisce con l'incasso: {d}"
    );
    let open: i64 = app::tenancy::run(tenant, async || {
        app::sql::query("select sum(open_cents)::bigint from installment_status")
            .scalar_one()
            .await
    })
    .await
    .unwrap();
    assert_eq!(open, 500);
}

/// L'elenco degli incassi dice cosa si elimina; l'eliminazione riapre la rata, scollega la banca e
/// lascia traccia solo nel registro. Ricevuta e chiusura di cassa la bloccano.
#[laravel::test]
async fn incasso_eliminato_per_sempre(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    structure(&ctx, &c).await;
    let entity = ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let banca = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cash-accounts",
        Some(json!({"legal_entity_id": entity, "kind": "bank", "name": "Banca", "methods": ["bank_transfer"]})),
    )
    .await)["id"]
        .clone();
    let mario = crate::offers::person(&ctx, &c, "Mario", "1980-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{mario}/charges"),
        Some(json!({"legal_entity_id": entity, "description": "Maglietta", "amount_cents": 9000,
            "revenue_category": null, "revenue_nature": "specific_consideration", "due_on": "2026-04-01"})),
    )
    .await);
    let installment = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{mario}/charges"),
        None,
    )
    .await)[0]["installments"][0]["id"]
        .clone();
    let pay = |method: &'static str, receipt: bool| {
        let (ctx, c, mario, installment) = (&ctx, &c, &mario, &installment);
        async move {
            ok(call(
                ctx,
                c,
                "POST",
                "/api/payments",
                Some(json!({"payer_person_id": mario, "method": method, "amount_cents": 1000,
                    "received_on": "2026-04-01", "installment_ids": [installment], "issue_receipt": receipt})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let wrong = pay("bank_transfer", false).await;
    let voided = pay("cash", false).await;
    let closed = pay("cash", false).await;
    let receipted = pay("cash", true).await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/payments/{voided}/void"),
        Some(json!({"reason": "doppio"})),
    )
    .await);
    let tenant = ctx.tenant(&ctx.a).await;
    app::tenancy::run(tenant, async || {
        app::sql::query(
            "insert into bank_transaction (legal_entity_id, booked_on, amount_cents, description,
                 fingerprint, cash_account_id, payment_id, matched_at)
             values ($1::uuid, '2026-04-02', 1000, 'Bonifico', 'fp-1', $2::uuid, $3::uuid, now())",
        )
        .bind(&entity)
        .bind(banca.as_str().unwrap())
        .bind(&wrong)
        .exec()
        .await?;
        app::sql::query(
            "with k as (insert into cash_closing (legal_entity_id, account_id, expected_cents, counted_cents, payments)
                        select $1::uuid, recorded_by_account_id, 1000, 1000, 1 from payment where id = $2::uuid
                        returning id)
             update payment set cash_closing_id = (select id from k) where id = $2::uuid",
        )
        .bind(&entity)
        .bind(&closed)
        .exec()
        .await
    })
    .await
    .unwrap();

    let list = ok(call(
        &ctx,
        &c,
        "GET",
        "/api/payments?from=2026-04-01&to=2026-04-01",
        None,
    )
    .await);
    let row = |id: &str| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|p| p["id"] == id)
            .unwrap()
    };
    assert_eq!(row(&wrong)["payer_party_id"], mario.as_str());
    for (id, can) in [
        (&wrong, true),
        (&voided, true),
        (&closed, false),
        (&receipted, false),
    ] {
        assert_eq!(row(id)["can_delete"], can, "{}", row(id));
    }

    // permessi, altro ente, incassi che altri dati citano
    let path = |id: &str| format!("/api/payments/{id}");
    let bookkeeper = crate::members::limited(&ctx, &c, "contabile", &["ledger.manage"]).await;
    let r = call(&ctx, &bookkeeper, "DELETE", &path(&wrong), None).await;
    assert_eq!(r.status, 403);
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let foreign = send(
        &ctx.app,
        "DELETE",
        &ctx.b,
        &path(&wrong),
        Some(&bruno),
        None,
    )
    .await;
    assert_eq!(foreign.status, 404);
    for id in [&closed, &receipted] {
        let r = call(&ctx, &c, "DELETE", &path(id), None).await;
        assert_eq!(r.status, 409);
        assert_eq!(r.body["error"]["code"], "payment.in_use");
    }

    for id in [&wrong, &voided] {
        let r = call(&ctx, &c, "DELETE", &path(id), None).await;
        assert_eq!(r.status, 204, "{}", r.body);
        let again = call(&ctx, &c, "DELETE", &path(id), None).await;
        assert_eq!(again.status, 404);
    }
    let counts: (i64, i64, i64, i64) = app::tenancy::run(tenant, async || {
        app::sql::query(
            "select (select count(*) from payment),
                    (select open_cents::bigint from installment_status),
                    (select count(*) from bank_transaction where payment_id is null and matched_at is null),
                    (select count(*) from audit_log where entity = 'payment' and action = 'delete')",
        )
        .one()
        .await
    })
    .await
    .unwrap();
    assert_eq!(counts, (2, 7_000, 1, 2));
}

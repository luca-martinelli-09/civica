//! Estratto conto assegnato a mano: la quota associativa rinnova il socio, il bonifico per la
//! scuola diventa una quota pagata, le uscite diventano spese, movimenti a mano o giroconti, e
//! tutto finisce sul conto bancario giusto della prima nota.

use crate::common::{login, send_raw, setup};
use crate::offerte::{call, ok, structure};
use serde_json::{Value, json};

#[laravel::test]
async fn righe_dell_estratto_assegnate_a_mano(app: laravel::Application) {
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
    let banca = account("Banca", "bank", json!(["bank_transfer"])).await;

    let socio = id(ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity,
        "code": "socio", "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": "board_resolution"})))
    .await));
    let person = |first: &'static str| {
        let (ctx, c) = (&ctx, &c);
        async move {
            id(ok(call(
                ctx,
                c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first, "last_name": "Rossi"})),
            )
            .await))
        }
    };
    let (leo, mario) = (person("Leo").await, person("Mario").await);
    let leo_m = id(ok(call(&ctx, &c, "POST", "/api/memberships", Some(json!({"legal_entity_id": entity,
        "party_id": leo, "membership_type_id": socio, "category": "ordinario", "admitted_on": "2025-03-01",
        "admission_ref": "Delibera 1/2025"})))
    .await));

    let csv = "Data;Importo;Descrizione;Controparte\n\
               10/11/2026;30,00;Quota associativa Rossi Leo;ROSSI LEO\n\
               11/11/2026;120,00;Scuola di musica chitarra;ROSSI MARIO\n\
               12/11/2026;-80,00;Fattura accordatura pianoforte;ACCORDI SRL\n\
               13/11/2026;-200,00;Prelievo per la cassa;\n\
               14/11/2026;-3,50;Commissioni;\n";
    let imported = send_raw(
        &ctx.app,
        "POST",
        &ctx.a,
        &format!("/api/bank/imports?cash_account_id={banca}"),
        Some(&c),
        csv.as_bytes().to_vec(),
    )
    .await;
    assert_eq!(imported.body["imported"], 5, "{}", imported.body);
    let rows = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/bank/transactions?cash_account_id={banca}"),
        None,
    )
    .await)["items"]
        .clone();
    let row = |text: &str| {
        rows.as_array()
            .unwrap()
            .iter()
            .find(|t| t["description"].as_str().unwrap().contains(text))
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    // la pagina dell'abbinamento legge la riga da sola, con le stesse proposte
    let id = row("associativa");
    let one = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/bank/transactions/{id}"),
        None,
    )
    .await);
    let listed = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == id.as_str())
        .unwrap();
    assert_eq!(&one, listed);
    let missing = call(
        &ctx,
        &c,
        "GET",
        "/api/bank/transactions/00000000-0000-0000-0000-000000000000",
        None,
    )
    .await;
    assert_eq!(missing.status, 404);
    let assign = |row: String, body: Value| {
        let (ctx, c) = (&ctx, &c);
        async move {
            call(
                ctx,
                c,
                "POST",
                &format!("/api/bank/transactions/{row}/assign"),
                Some(body),
            )
            .await
        }
    };

    // la quota del socio: incasso con ricevuta e periodo del 2026 dal giorno del bonifico
    let quota = ok(assign(
        row("associativa"),
        json!({"kind": "membership", "membership_id": leo_m}),
    )
    .await);
    assert!(quota["receipt"]["number"].is_string());
    let member = ok(call(&ctx, &c, "GET", &format!("/api/memberships/{leo_m}"), None).await);
    assert!(
        member.to_string().contains("2026-12-31"),
        "periodo rinnovato: {member}"
    );
    let again = assign(
        row("associativa"),
        json!({"kind": "membership", "membership_id": leo_m}),
    )
    .await;
    assert_eq!(again.body["error"]["code"], "payment.invalid");

    // la scuola di musica: una quota nuova, già pagata
    ok(assign(
        row("chitarra"),
        json!({"kind": "charge", "person_id": mario, "description": "Scuola di musica: chitarra"}),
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
    assert_eq!(charges[0]["installments"][0]["paid_cents"], 12000);

    // una spesa non può essere un'entrata, e un'entrata non può essere una spesa
    let wrong = assign(
        row("chitarra"),
        json!({"kind": "expense", "description": "x"}),
    )
    .await;
    assert_eq!(wrong.status, 400);
    ok(assign(
        row("accordatura"),
        json!({"kind": "expense", "description": "Accordatura pianoforte", "supplier": "Accordi srl"}),
    )
    .await);
    ok(assign(
        row("Prelievo"),
        json!({"kind": "transfer", "other_account_id": cassa}),
    )
    .await);
    ok(assign(
        row("Commissioni"),
        json!({"kind": "entry", "description": "Commissioni bancarie"}),
    )
    .await);

    let rows = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/bank/transactions?cash_account_id={banca}"),
        None,
    )
    .await)["items"]
        .clone();
    let labels: Vec<String> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            assert_eq!(t["assigned"], true, "{t}");
            t["matched_label"].as_str().unwrap_or_default().to_owned()
        })
        .collect();
    assert!(labels.contains(&"spesa: Accordatura pianoforte".to_owned()));
    assert!(labels.contains(&"giroconto con Cassa".to_owned()));

    // in prima nota tutto sul conto della banca: 30 + 120 - 80 - 200 - 3,50; la cassa riceve 200
    let total = |account: &str| {
        let (ctx, c, account) = (&ctx, &c, account.to_owned());
        async move {
            let list = ok(call(
                ctx,
                c,
                "GET",
                &format!("/api/movements?cash_account_id={account}"),
                None,
            )
            .await);
            list.as_array()
                .or(list["movements"].as_array())
                .or(list["items"].as_array())
                .unwrap()
                .iter()
                .map(|m| m["amount_cents"].as_i64().unwrap())
                .sum::<i64>()
        }
    };
    assert_eq!(total(&banca).await, 3000 + 12000 - 8000 - 20000 - 350);
    assert_eq!(total(&cassa).await, 20000);

    // due commissioni uguali lo stesso giorno sono due movimenti; il file reimportato non ne aggiunge
    let twice = "Data;Importo;Descrizione;Controparte\n\
                 15/11/2026;-1,50;Commissione bonifico;\n\
                 15/11/2026;-1,50;Commissione bonifico;\n";
    let path = format!("/api/bank/imports?cash_account_id={banca}");
    let import = || {
        send_raw(
            &ctx.app,
            "POST",
            &ctx.a,
            &path,
            Some(&c),
            twice.as_bytes().to_vec(),
        )
    };
    let first = import().await;
    assert_eq!(
        (
            first.body["imported"].as_i64(),
            first.body["duplicates"].as_i64()
        ),
        (Some(2), Some(0))
    );
    let again = import().await;
    assert_eq!(
        (
            again.body["imported"].as_i64(),
            again.body["duplicates"].as_i64()
        ),
        (Some(0), Some(2))
    );
}

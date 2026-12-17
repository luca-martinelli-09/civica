//! Filtri e ordini delle liste della contabilità e dell'inventario: ogni filtro si applica, un
//! valore che non c'è è un 400, l'ordine viene solo dall'elenco ammesso e l'altro ente non vede.

use crate::common::{login, send, setup};
use crate::offers::{call, ok, person, structure};
use app::models::Payment;
use app::sql::{self, Fetch as _};
use app::tenancy;
use laravel::model::create;
use laravel::time::civil::Date;
use serde_json::{Value, json};
use uuid::Uuid;

/// Gli importi dei movimenti di una risposta, nell'ordine dato.
fn amounts(v: &Value) -> Vec<i64> {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["amount_cents"].as_i64().unwrap())
        .collect()
}

#[laravel::test]
async fn prima_nota_filtrata_e_ordinata(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    structure(&ctx, &c).await;
    let entity: Uuid = ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"][0]
        ["id"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let cassa = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cash-accounts",
        Some(
            json!({"legal_entity_id": entity, "kind": "cash", "name": "Cassa",
                    "methods": ["cash", "bank_transfer"]}),
        ),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let payer: Uuid = person(&ctx, &c, "Lia", "2010-03-01").await.parse().unwrap();
    // una spesa di 80 €
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/expenses",
        Some(
            json!({"cash_account_id": cassa, "supplier": "Liuteria", "description": "Corde",
                    "amount_cents": 8000, "paid_on": "2026-03-01"}),
        ),
    )
    .await);
    // 50 € in contanti da Lia con la ricevuta, 120 € di bonifico abbinato in banca
    let tenant = ctx.tenant(&ctx.a).await;
    let cassa_id: Uuid = cassa.parse().unwrap();
    tenancy::run(tenant, async || {
        let lia = create!(Payment {
            legal_entity_id: entity,
            payer_person_id: Some(payer),
            method: "cash",
            amount_cents: 5000,
            status: "succeeded",
            received_on: "2026-02-10".parse::<Date>().unwrap(),
        })
        .await?;
        let bonifico = create!(Payment {
            legal_entity_id: entity,
            method: "bank_transfer",
            amount_cents: 12000,
            status: "succeeded",
            received_on: "2026-02-12".parse::<Date>().unwrap(),
        })
        .await?;
        sql::query(
            "insert into fiscal_document (legal_entity_id, kind, year, number, issued_on, payment_id, issuer, recipient, lines, total_cents)
             values ($1, 'receipt', 2026, 1, '2026-02-10', $2, '{}', '{}', '[]', 5000)",
        )
        .bind(entity)
        .bind(lia.id)
        .exec()
        .await?;
        sql::query(
            "insert into bank_transaction (legal_entity_id, booked_on, amount_cents, fingerprint, payment_id, cash_account_id)
             values ($1, '2026-02-12', 12000, 'bonifico-1', $2, $3)",
        )
        .bind(entity)
        .bind(bonifico.id)
        .bind(cassa_id)
        .exec()
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    let list = |q: String| {
        let (ctx, c) = (&ctx, &c);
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
    let got = |q: &str| {
        let q = q.to_owned();
        let list = &list;
        async move { amounts(&ok(list(q).await)) }
    };
    assert_eq!(got("").await, [5000, 12000, -8000], "per data");
    assert_eq!(got("&direction=in").await, [5000, 12000]);
    assert_eq!(got("&direction=out").await, [-8000]);
    assert!(got("&direction=transfer").await.is_empty());
    assert_eq!(
        got("&amount_min=6000").await,
        [12000, -8000],
        "importo in valore assoluto"
    );
    assert_eq!(got("&amount_max=6000").await, [5000]);
    assert_eq!(got("&matched=true").await, [12000]);
    assert_eq!(got("&matched=false").await, [5000, -8000]);
    assert_eq!(got("&has_document=true").await, [5000]);
    assert_eq!(got("&has_document=false").await, [12000, -8000]);
    assert_eq!(got(&format!("&party_id={payer}")).await, [5000]);
    assert!(
        got("&category=quote").await.is_empty(),
        "nessun addebito con la voce"
    );
    assert_eq!(
        got("&sort=-amount").await,
        [12000, -8000, 5000],
        "in valore assoluto"
    );
    assert_eq!(got("&sort=amount").await, [5000, -8000, 12000]);
    assert_eq!(got("&sort=-date").await, [-8000, 12000, 5000]);
    // «Nessuno»: i movimenti senza soggetto, metodo, tag o centro
    assert_eq!(got("&empty=party_id").await, [12000, -8000]);
    assert_eq!(got("&empty=method").await, [-8000]);
    assert_eq!(
        got("&empty=tag_id,cost_center_id,category").await,
        [5000, 12000, -8000]
    );
    assert!(got("&empty=cash_account_id&direction=out").await.is_empty());

    // valori fuori elenco: 400, mai un ordine libero né un filtro ignorato
    for bad in [
        "&sort=amount_cents",
        "&sort=-day;drop",
        "&empty=tag",
        "&direction=sideways",
        "&matched=forse",
        "&amount_min=dieci",
    ] {
        assert_eq!(list(bad.to_owned()).await.status, 400, "{bad}");
    }

    // l'esportazione della prima nota segue gli stessi filtri e lo stesso ordine della pagina
    let export = |q: String| {
        let (ctx, c) = (&ctx, &c);
        async move {
            call(
                ctx,
                c,
                "GET",
                &format!(
                    "/api/lists/movements/preview?from=2026-01-01&to=2026-12-31&columns=Controparte{q}"
                ),
                None,
            )
            .await
        }
    };
    let subjects = |q: &str| {
        let q = q.to_owned();
        let export = &export;
        async move {
            ok(export(q).await)["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| r[0].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(subjects("&direction=out").await, ["Liuteria"]);
    assert_eq!(subjects("&q=corde").await, ["Liuteria"]);
    assert_eq!(
        subjects("&direction=out&empty=party_id,method,tag_id,cost_center_id,category").await,
        ["Liuteria"]
    );
    assert!(
        subjects("&direction=out&empty=cash_account_id")
            .await
            .is_empty()
    );
    let lia = subjects(&format!("&party_id={payer}")).await;
    assert!(lia.len() == 1 && lia[0].contains("Lia"), "{lia:?}");
    let by_amount = subjects("&sort=-amount").await;
    assert!(
        by_amount.len() == 3 && by_amount[1] == "Liuteria" && by_amount[2].contains("Lia"),
        "{by_amount:?}"
    );
    assert_eq!(
        subjects("&amount_min=6000&matched=false").await,
        ["Liuteria"]
    );
    assert_eq!(
        subjects("&sort=-Controparte&has_document=false")
            .await
            .len(),
        2
    );
    for bad in [
        "&direction=sideways",
        "&sort=bogus",
        "&matched=forse",
        "&amount_max=dieci",
    ] {
        assert_eq!(export(bad.to_owned()).await.status, 400, "{bad}");
    }
    let file = call(
        &ctx,
        &c,
        "GET",
        "/api/lists/movements/file?from=2026-01-01&to=2026-12-31&direction=out&columns=Controparte&format=xlsx",
        None,
    )
    .await;
    assert_eq!(file.status, 200);
    assert_eq!(
        app::tabular::read(&file.raw).unwrap().len(),
        2,
        "intestazione e una riga"
    );

    // l'altro ente non vede i movimenti di questo
    let b = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let r = send(
        &ctx.app,
        "GET",
        &ctx.b,
        "/api/movements?from=2026-01-01&to=2026-12-31&direction=in",
        Some(&b),
        None,
    )
    .await;
    assert!(r.status.is_success() || r.status == 403, "{}", r.status);
    if r.status.is_success() {
        assert!(amounts(&r.body).is_empty(), "{}", r.body);
    }
}

#[laravel::test]
async fn inventario_filtrato_e_ordinato(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let options = ok(call(&ctx, &c, "GET", "/api/asset-options", None).await);
    let conditions: Vec<String> = options["conditions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["code"].as_str().unwrap().to_owned())
        .collect();
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-categories",
        Some(json!({"code": "clarinetti", "name": "Clarinetti", "mode": "item"})),
    )
    .await);
    let mut ids = vec![];
    for (name, condition) in [("Alfa", &conditions[0]), ("Beta", &conditions[1])] {
        let id = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/assets",
            Some(
                json!({"name": name, "category": "clarinetti", "section_id": unit,
                        "status": "available", "condition": condition}),
            ),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .parse::<Uuid>()
            .unwrap();
        ids.push(id);
    }
    let tenant = ctx.tenant(&ctx.a).await;
    let beta = ids[1];
    tenancy::run(tenant, async || {
        sql::query("update asset set disposed_on = '2026-05-01' where id = $1")
            .bind(beta)
            .exec()
            .await
    })
    .await
    .unwrap();

    let names = |q: String| {
        let (ctx, c) = (&ctx, &c);
        async move {
            ok(call(ctx, c, "GET", &format!("/api/assets?{q}"), None).await)["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|a| a["name"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(names("sort=-name".into()).await, ["Beta", "Alfa"]);
    assert_eq!(names("sort=name".into()).await, ["Alfa", "Beta"]);
    assert_eq!(names("disposed=true".into()).await, ["Beta"]);
    assert_eq!(names("disposed=false".into()).await, ["Alfa"]);
    assert!(names("on_loan=true".into()).await.is_empty());
    assert_eq!(
        names(format!("condition={}", conditions[0])).await,
        ["Alfa"]
    );
    assert_eq!(
        names("sort=name&empty=location".into()).await,
        ["Alfa", "Beta"]
    );
    for bad in [
        "empty=status",
        "sort=a.code",
        "disposed=forse",
        "section_id=abc",
    ] {
        let r = call(&ctx, &c, "GET", &format!("/api/assets?{bad}"), None).await;
        assert_eq!(r.status, 400, "{bad}");
    }

    let b = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let r = send(
        &ctx.app,
        "GET",
        &ctx.b,
        "/api/assets?disposed=true",
        Some(&b),
        None,
    )
    .await;
    assert!(r.status.is_success() || r.status == 403, "{}", r.status);
    if r.status.is_success() {
        assert_eq!(r.body["items"], json!([]), "l'altro ente non vede i beni");
    }
}

//! Import guidato da Excel: soci, rate aperte e beni in consegna tornano con il file (righe e
//! totali, scartate comprese); la prova a vuoto non lascia nulla; l'annullamento riporta l'ente
//! com'era, ma non finché le righe servono a un altro import.

use crate::common::{Ctx, login, send_raw, setup};
use crate::offers::{call, ok, structure};
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};
use uuid::Uuid;

async fn counts(ctx: &Ctx) -> Vec<i64> {
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    let row: (i64, i64, i64, i64, i64, i64) = tenancy::run(tenant, async || {
        let row: (i64, i64, i64, i64, i64, i64) = sql::query(
            "select (select count(*) from person), (select count(*) from membership), (select count(*) from charge),
                    (select count(*) from installment), (select count(*) from asset_loan), (select count(*) from payment)",
        )
        .one().await?;
        Ok::<_, laravel::Error>(row)
    })
    .await
    .unwrap();
    vec![row.0, row.1, row.2, row.3, row.4, row.5]
}

/// Carica il file e lo importa con l'abbinamento suggerito.
async fn import(
    ctx: &Ctx,
    c: &str,
    kind: &str,
    csv: &str,
    dry_run: bool,
) -> (String, Value, Value) {
    let up = send_raw(
        &ctx.app,
        "POST",
        &ctx.a,
        &format!("/api/imports?kind={kind}&file_name={kind}.csv"),
        Some(c),
        csv.as_bytes().to_vec(),
    )
    .await;
    assert_eq!(up.status, 201, "{}", up.body);
    let id = up.body["id"].as_str().unwrap().to_owned();
    let report = run(ctx, c, &id, &up.body["mapping"], dry_run).await;
    (id, up.body["mapping"].clone(), report)
}

async fn run(ctx: &Ctx, c: &str, id: &str, mapping: &Value, dry_run: bool) -> Value {
    ok(call(
        ctx,
        c,
        "POST",
        &format!("/api/imports/{id}/runs"),
        Some(json!({"mapping": mapping, "dry_run": dry_run})),
    )
    .await)
}

#[laravel::test]
async fn soci_rate_e_consegne_tornano_col_file_e_si_annullano(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    let entity = tenancy::run(tenant, async || {
        let entity: Uuid = sql::query("select id from legal_entity where code = 'parrocchia'")
            .scalar_one()
            .await?;
        Ok::<_, laravel::Error>(entity)
    })
    .await
    .unwrap();
    ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "rollover_day": "10-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}, {"code": "allievo", "name": "Allievo"}], "admission_mode": "board_resolution"}))).await);
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-categories",
        Some(json!({"code": "clarinetti", "name": "Clarinetti", "mode": "item"})),
    )
    .await);
    for code in ["CLA-0001", "CLA-0002"] {
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/assets",
            Some(
                json!({"code": code, "name": "Clarinetto", "category": "clarinetti",
            "section_id": unit, "status": "available", "condition": "good"}),
            ),
        )
        .await);
    }
    let before = counts(&ctx).await;

    // soci: tre righe buone, una con un tipo di tessera che non c'è
    // con la quota pagata: sul periodo del file (Mario) o su quello del giorno del pagamento (Ugo)
    let members = "Cognome;Nome;Codice fiscale;Tipo tessera;Categoria;Data ammissione;Numero socio;Delibera;Quota dal;Quota al;Quota pagata;Pagata il;Metodo;ID\n\
        Rossi;Mario;RSSMRA80A01L781K;socio;ordinario;10/01/2020;12;Verbale 3/2020;01/01/2026;31/12/2026;25,00;10/01/2026;Bonifico;S1\n\
        Bianchi;Lia;BNCLIA05E41L781Z;Socio;allievo;15/09/2024;;;;;;;;S2\n\
        Verdi;Ugo;;socio;;01/02/2025;;;;;20;01/02/2025;contanti;S3\n\
        Neri;Ada;;vip;;01/02/2025;;;;;15;01/02/2025;;S4\n";
    let (dry_id, mapping, dry) = import(&ctx, &c, "members", members, true).await;
    assert_eq!(
        (
            dry["rows"].as_i64(),
            dry["imported"].as_i64(),
            dry["persons_created"].as_i64()
        ),
        (Some(4), Some(3), Some(3)),
        "{dry}"
    );
    assert_eq!(dry["errors"][0]["line"], 5);
    assert_eq!(dry["errors"][0]["code"], "import.invalid");
    assert_eq!(dry["balanced"], true, "{dry}");
    assert_eq!(
        (
            dry["file_amount_cents"].as_i64(),
            dry["imported_amount_cents"].as_i64(),
            dry["rejected_amount_cents"].as_i64()
        ),
        (Some(6000), Some(4500), Some(1500)),
        "la quadratura comprende le quote pagate: {dry}"
    );
    assert_eq!(
        counts(&ctx).await,
        before,
        "la prova a vuoto non lascia nulla"
    );
    let up = ok(call(&ctx, &c, "GET", "/api/imports", None).await);
    assert!(
        up["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == dry_id.as_str() && r["status"] == "ready")
    );
    let real = run(&ctx, &c, &dry_id, &mapping, false).await;
    assert_eq!(
        (
            real["imported"].as_i64(),
            real["imported_in_db"].as_i64(),
            real["balanced"].as_bool()
        ),
        (Some(3), Some(3), Some(true))
    );
    let after = counts(&ctx).await;
    assert_eq!(
        (after[2] - before[2], after[5] - before[5]),
        (2, 2),
        "le due quote pagate: un addebito e un incasso ciascuna"
    );
    let open: i64 = tenancy::run(ctx.tenant(&ctx.a).await, async || {
        let (n,): (i64,) = sql::query(
            "select count(*) from membership_period
             where charge_id in (select entity_id from import_row where entity = 'charge')",
        )
        .one()
        .await?;
        Ok::<_, laravel::Error>(n)
    })
    .await
    .unwrap();
    assert_eq!(open, 2, "l'addebito è sul periodo coperto");
    let again = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/imports/{dry_id}/runs"),
        Some(json!({"mapping": {}, "dry_run": false})),
    )
    .await;
    assert_eq!(again.status, 400, "un file si importa una volta");
    let book = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/memberships?legal_entity_id={}", entity),
        None,
    )
    .await);
    let numbers: Vec<i64> = book
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["member_number"].as_i64().unwrap())
        .collect();
    assert!(
        numbers.contains(&12),
        "il numero del file resta: {numbers:?}"
    );
    let mario = book
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["member_number"] == 12)
        .unwrap();
    assert_eq!(
        mario["admission_ref"], "Verbale 3/2020",
        "la delibera del file resta"
    );

    // rate aperte: Mario c'è già, Lia pure; due righe scartate con il loro importo
    let installments = "Cognome;Nome;Codice fiscale;Descrizione;Importo;Scadenza;Sezione;Rif\n\
        Rossi;Mario;RSSMRA80A01L781K;Seconda rata;120,50;31/01/2027;oratorio;R1\n\
        Rossi;Mario;RSSMRA80A01L781K;Terza rata;120,50;28/02/2027;oratorio;R2\n\
        Bianchi;Lia;BNCLIA05E41L781Z;Rata unica;80;31/01/2027;oratorio;R3\n\
        Gialli;Ivo;;Rata;abc;31/01/2027;oratorio;R4\n\
        Blu;Eva;;Rata;50,00;;oratorio;R5\n";
    let (rates_id, _, rates) = import(&ctx, &c, "installments", installments, false).await;
    assert_eq!(
        (
            rates["file_amount_cents"].as_i64(),
            rates["imported_amount_cents"].as_i64(),
            rates["rejected_amount_cents"].as_i64()
        ),
        (Some(37100), Some(32100), Some(5000)),
        "{rates}"
    );
    assert_eq!(
        (
            rates["persons_matched"].as_i64(),
            rates["persons_created"].as_i64()
        ),
        (Some(2), Some(0))
    );
    assert_eq!(rates["balanced"], true);
    let dup = import(&ctx, &c, "installments", "Cognome;Nome;Descrizione;Importo;Scadenza;Sezione;Rif\nRossi;Mario;Doppia;10;31/01/2027;oratorio;R1\n", true).await.2;
    assert_eq!(
        dup["errors"][0]["detail"],
        "riferimento esterno già importato"
    );

    // beni in consegna: il secondo clarinetto è lo stesso, già consegnato
    let loans = "Cognome;Nome;Codice fiscale;Strumento;Data consegna;Cauzione;ID\n\
        Rossi;Mario;RSSMRA80A01L781K;cla-0001;01/10/2026;50;L1\n\
        Bianchi;Lia;BNCLIA05E41L781Z;CLA-0001;01/10/2026;;L2\n";
    let (loans_id, _, lr) = import(&ctx, &c, "loans", loans, false).await;
    assert_eq!(
        (
            lr["imported"].as_i64(),
            lr["imported_amount_cents"].as_i64()
        ),
        (Some(1), Some(5000)),
        "{lr}"
    );
    assert_eq!(lr["errors"][0]["code"], "asset.on_loan");

    // l'annullamento dei soci aspetta quello delle rate, che usano le loro persone
    let blocked = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/imports/{dry_id}/reversal"),
        None,
    )
    .await;
    assert_eq!(blocked.status, 409, "{}", blocked.body);
    assert_eq!(blocked.body["error"]["code"], "import.undo_blocked");
    for id in [&loans_id, &rates_id, &dry_id] {
        let r = call(
            &ctx,
            &c,
            "POST",
            &format!("/api/imports/{id}/reversal"),
            None,
        )
        .await;
        assert_eq!(r.status, 204, "{}", r.body);
    }
    assert_eq!(counts(&ctx).await, before, "l'ente torna com'era");
    let options = ok(call(&ctx, &c, "GET", "/api/assets?q=CLA-0001", None).await)["items"].clone();
    assert_eq!(
        options.as_array().map(|a| a[0]["status"].clone()),
        Some(json!("available")),
        "{options}"
    );

    // abbinamenti salvati
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/import-mappings",
        Some(json!({"kind": "installments", "name": "Vecchio gestionale",
        "mapping": {"Causale": "description", "Euro": "amount"}})),
    )
    .await);
    let saved = ok(call(
        &ctx,
        &c,
        "GET",
        "/api/import-mappings?kind=installments",
        None,
    )
    .await);
    assert_eq!(saved[0]["mapping"]["Euro"], "amount");
}

/// Un valore fuori dall'elenco in una query è un 400 col codice che il web traduce, non con la
/// frase inglese della regola di Laravel.
#[laravel::test]
async fn query_non_valida_col_codice_dell_api(app: laravel::Application) {
    let ctx = crate::common::setup(&app).await;
    let cookie = crate::common::login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let res = crate::common::send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/import-mappings?kind=nessuno",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(res.status, axum::http::StatusCode::BAD_REQUEST);
    assert_eq!(res.body["error"]["code"], "request.invalid");
}

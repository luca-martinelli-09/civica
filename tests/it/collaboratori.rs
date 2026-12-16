//! Staff: incarico con compenso, lettera con presa visione, compenso dal registro, IBAN cifrato
//! verificato dal tesoriere, distinta dei bonifici: un IBAN cambiato e non verificato resta fuori.

use crate::common::{login, setup};
use crate::offerte::{call, ok, structure};
use app::models::{LegalEntity, Occurrence};
use app::tenancy;
use laravel::db::values;
use laravel::model::create;
use laravel::time::{Timestamp, ToSpan};
use serde_json::json;

#[laravel::test]
async fn iban_non_verificato_fuori_dalla_distinta(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: serde_json::Value| v["id"].as_str().unwrap().to_owned();
    let (unit, kind) = structure(&ctx, &c).await;
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        LegalEntity::query()
            .update_values(values! { sepa_iban: "IT60X0542811101000000123456" })
            .await
    })
    .await
    .unwrap();
    let entity: String = ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"]
        [0]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let person = |first: &'static str, email: &'static str| {
        let (ctx, c) = (&ctx, &c);
        async move {
            ok(call(
                ctx,
                c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first, "last_name": "Rossi", "email": email})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let (marco, sara) = (
        person("Marco", "marco.staff@example.org").await,
        person("Sara", "sara.staff@example.org").await,
    );
    let engage = |p: &str, rate: serde_json::Value| {
        json!({"person_id": p, "section_id": unit, "classification": "sport_work",
        "role": "teacher", "valid_from": "2026-09-01", "rate": rate})
    };
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/engagements",
        Some(json!({"person_id": marco, "section_id": unit,
        "classification": "sport_work", "role": "astronauta", "valid_from": "2026-09-01"})),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "staff.invalid",
        "ruolo fuori dall'elenco"
    );
    let em = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/engagements",
        Some(engage(
            &marco,
            json!({"kind": "hourly", "amount_cents": 2500}),
        )),
    )
    .await));
    let es = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/engagements",
        Some(engage(
            &sara,
            json!({"kind": "per_lesson", "amount_cents": 2000}),
        )),
    )
    .await));

    // le lezioni registrate: due svolte per Marco (una annullata), due per Sara
    let offer = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "corso", "name": "Corso",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await));
    tenancy::run(tenant, async || {
        for (who, day, minutes, active) in [
            (&marco, 5, 60, true),
            (&marco, 12, 60, true),
            (&marco, 19, 60, false),
            (&sara, 6, 45, true),
            (&sara, 13, 45, true),
        ] {
            let starts: Timestamp = format!("2026-10-{day:02}T15:00:00Z").parse().unwrap();
            create!(Occurrence {
                offer_id: offer.parse::<uuid::Uuid>().unwrap(),
                origin: "extra",
                starts_at: starts,
                ends_at: starts + minutes.minutes(),
                staff_person_id: who.parse::<uuid::Uuid>().unwrap(),
                state: "held",
                active: active,
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    // lettera d'incarico e presa visione dal portale
    let m = crate::portale::account_for(&ctx, &c, &marco, "marco.staff@example.org").await;
    // l'anteprima: la stessa lettera, senza emettere niente
    let letter_preview = format!("/api/engagements/{em}/letter/preview");
    let preview = call(&ctx, &c, "POST", &letter_preview, None).await;
    assert_eq!(preview.status, 200, "{}", preview.body);
    let page = String::from_utf8_lossy(&preview.raw);
    assert!(
        page.contains("Marco Rossi") && page.contains("25,00 €"),
        "{page}"
    );
    let issued = format!("/api/persons/{marco}/issued-documents");
    assert_eq!(
        call(&ctx, &c, "GET", &issued, None).await.body,
        json!([]),
        "l'anteprima non emette"
    );
    let reader = crate::soci::limited(&ctx, &c, "lettrice", &["person.read"]).await;
    let denied = call(&ctx, &reader, "POST", &letter_preview, None).await;
    assert_eq!(denied.status, 403, "serve staff.manage");
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/engagements/{em}/letter"),
        None,
    )
    .await);
    let mine = ok(call(&ctx, &m, "GET", "/api/portal/engagements", None).await);
    assert!(
        mine[0]["letter_document_id"].is_string() && mine[0]["letter_acknowledged_at"].is_null(),
        "{mine}"
    );
    // la lettera emessa si legge: la segreteria e l'intestatario sì, un'altra persona no
    let read = format!(
        "/api/issued-documents/{}/preview",
        mine[0]["letter_document_id"].as_str().unwrap()
    );
    for who in [&c, &reader, &m] {
        let page = call(&ctx, who, "GET", &read, None).await;
        assert_eq!(page.status, 200, "{}", page.body);
        assert!(String::from_utf8_lossy(&page.raw).contains("Marco Rossi"));
    }
    let s = crate::portale::account_for(&ctx, &c, &sara, "sara.staff@example.org").await;
    assert_eq!(call(&ctx, &s, "GET", &read, None).await.status, 404);
    assert_eq!(
        call(
            &ctx,
            &m,
            "POST",
            &format!("/api/portal/engagements/{em}/acknowledgement"),
            None
        )
        .await
        .status,
        204
    );
    assert_eq!(
        call(
            &ctx,
            &m,
            "POST",
            &format!("/api/portal/engagements/{es}/acknowledgement"),
            None
        )
        .await
        .status,
        404,
        "non è suo"
    );

    // compensi di ottobre dal registro
    let p = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/engagements/{em}/compensation-preview?from=2026-10-01&to=2026-10-31"),
        None,
    )
    .await);
    assert_eq!(
        (
            p["lessons"].as_i64(),
            p["minutes"].as_i64(),
            p["amount_cents"].as_i64()
        ),
        (Some(2), Some(120), Some(5000))
    );
    let october = json!({"period_start": "2026-10-01", "period_end": "2026-10-31"});
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/engagements/{em}/compensations"),
        Some(october.clone()),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/engagements/{es}/compensations"),
        Some(october.clone()),
    )
    .await);
    let again = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/engagements/{em}/compensations"),
        Some(october),
    )
    .await;
    assert_eq!(again.body["error"]["code"], "staff.invalid");

    // IBAN: Marco lo comunica dal portale, il tesoriere lo verifica; quello di Sara no
    let r = call(
        &ctx,
        &m,
        "POST",
        &format!("/api/persons/{marco}/payee-account"),
        Some(json!({"iban": "IT00X0000000000000000000000", "holder_name": "Marco Rossi"})),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "staff.invalid", "IBAN sbagliato");
    let account = id(ok(call(
        &ctx,
        &m,
        "POST",
        &format!("/api/persons/{marco}/payee-account"),
        Some(json!({"iban": "IT60 X054 2811 1010 0000 0123 456", "holder_name": "Marco Rossi"})),
    )
    .await));
    assert_eq!(
        call(
            &ctx,
            &m,
            "POST",
            &format!("/api/payee-accounts/{account}/verification"),
            None
        )
        .await
        .status,
        403
    );
    let sara_account = id(ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{sara}/payee-account"),
        Some(json!({"iban": "IT42L1234512345123456789012", "holder_name": "Sara Rossi"})),
    )
    .await));
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/payee-accounts/{sara_account}/verification"),
        None,
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "staff.invalid",
        "chi inserisce non verifica"
    );
    assert_eq!(
        call(
            &ctx,
            &c,
            "POST",
            &format!("/api/payee-accounts/{account}/verification"),
            None
        )
        .await
        .status,
        204
    );
    let shown = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{marco}/payee-account"),
        None,
    )
    .await);
    assert_eq!(shown["iban_last4"], "3456");
    assert!(shown["verified_at"].is_string());

    let batch = json!({"legal_entity_id": entity, "execution_date": "2026-11-10"});
    let paid = ok(call(&ctx, &c, "POST", "/api/payout-batches", Some(batch.clone())).await);
    assert_eq!(paid["included"].as_array().unwrap().len(), 1, "{paid}");
    assert_eq!(paid["total_cents"], 5000);
    assert_eq!(paid["excluded"][0]["reason"], "not_verified");
    let xml = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/payout-batches/{}/xml", paid["id"].as_str().unwrap()),
        None,
    )
    .await;
    let text = String::from_utf8_lossy(&xml.raw).to_string();
    assert!(
        text.contains("pain.001.001.09")
            && text.contains("IT60X0542811101000000123456")
            && text.contains("<InstdAmt Ccy=\"EUR\">50.00</InstdAmt>"),
        "{text}"
    );

    // Marco cambia IBAN: finché il tesoriere non lo verifica, il compenso di novembre resta fuori
    ok(call(
        &ctx,
        &m,
        "POST",
        &format!("/api/persons/{marco}/payee-account"),
        Some(json!({"iban": "IT42L1234512345123456789012", "holder_name": "Marco Rossi"})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/engagements/{em}/compensations"),
        Some(
            json!({"period_start": "2026-11-01", "period_end": "2026-11-30", "amount_cents": 3000}),
        ),
    )
    .await);
    let r = call(&ctx, &c, "POST", "/api/payout-batches", Some(batch)).await;
    assert_eq!(
        r.body["error"]["code"], "staff.invalid",
        "nessuno con l'IBAN verificato: {}",
        r.body
    );
    let unpaid = ok(call(&ctx, &c, "GET", "/api/compensations?unpaid=true", None).await);
    assert_eq!(
        unpaid.as_array().unwrap().len(),
        2,
        "novembre di Marco e ottobre di Sara: {unpaid}"
    );
}

#[laravel::test]
async fn soglie_registro_dei_volontari_e_rimborsi(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: serde_json::Value| v["id"].as_str().unwrap().to_owned();
    let (unit, _) = structure(&ctx, &c).await;
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        LegalEntity::query()
            .update_values(values! { sepa_iban: "IT60X0542811101000000123456" })
            .await
    })
    .await
    .unwrap();
    let entity: String = ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"]
        [0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let person = |first: &'static str, email: &'static str| {
        let (ctx, c) = (&ctx, &c);
        async move {
            ok(call(
                ctx,
                c,
                "POST",
                "/api/persons",
                Some(
                    json!({"first_name": first, "last_name": "Bianchi", "email": email,
                "tax_code": null, "birth_date": "1990-03-03"}),
                ),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let luca = person("Luca", "luca.allenatore@example.org").await;
    let paola = person("Paola", "paola.volontaria@example.org").await;
    let coach = id(ok(call(&ctx, &c, "POST", "/api/engagements", Some(json!({"person_id": luca, "section_id": unit,
        "classification": "sport_work", "role": "coach", "valid_from": "2026-01-01", "rate": {"kind": "flat", "amount_cents": 140000}}))).await));
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/engagements",
        Some(json!({"person_id": paola, "section_id": unit,
        "classification": "volunteer", "role": "assistant", "valid_from": "2026-03-01"})),
    )
    .await);

    // soglie: 4.200 € qui, vicino ai 5.000; con 1.000 € dichiarati altrove li supera
    for month in ["03", "06", "09"] {
        ok(call(&ctx, &c, "POST", &format!("/api/engagements/{coach}/compensations"),
            Some(json!({"period_start": format!("2026-{month}-01"), "period_end": format!("2026-{month}-28")}))).await);
    }
    let rows = ok(call(&ctx, &c, "GET", "/api/staff-thresholds?year=2026", None).await);
    assert_eq!(
        (
            rows[0]["total_cents"].as_i64(),
            rows[0]["near_cents"].as_i64(),
            rows[0]["crossed_cents"].as_i64()
        ),
        (Some(420000), Some(500000), None),
        "{rows}"
    );
    let l = crate::portale::account_for(&ctx, &c, &luca, "luca.allenatore@example.org").await;
    assert_eq!(
        call(
            &ctx,
            &l,
            "PUT",
            &format!("/api/persons/{luca}/compensation-declaration"),
            Some(json!({"year": 2026, "other_entities_cents": 100000}))
        )
        .await
        .status,
        204
    );
    let rows = ok(call(&ctx, &c, "GET", "/api/staff-thresholds?year=2026", None).await);
    assert_eq!(
        (
            rows[0]["total_cents"].as_i64(),
            rows[0]["crossed_cents"].as_i64(),
            rows[0]["declared"].as_bool()
        ),
        (Some(520000), Some(500000), Some(true)),
        "un avviso, nessun blocco: {rows}"
    );
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/engagements/{coach}/compensations"),
        Some(json!({"period_start": "2026-10-01", "period_end": "2026-10-31"})),
    )
    .await);

    // i volontari di oggi e la copertura della polizza; il registro è l'esportazione dei rapporti
    let coverage = ok(call(&ctx, &c, "GET", "/api/volunteer-coverage", None).await);
    assert_eq!(
        (
            coverage["volunteers"].as_i64(),
            coverage["insured"].as_bool()
        ),
        (Some(1), Some(false)),
        "{coverage}"
    );
    let r = call(&ctx, &c, "POST", "/api/insurance-policies", Some(json!({"legal_entity_id": entity, "insurer": "Assicura",
        "number": "VOL-1", "covers": ["volontari"], "valid_from": "2026-01-01", "valid_to": "2026-12-31"}))).await;
    assert_eq!(
        r.body["error"]["code"], "staff.invalid",
        "coperture dal catalogo"
    );
    ok(call(&ctx, &c, "POST", "/api/insurance-policies", Some(json!({"legal_entity_id": entity, "insurer": "Assicura",
        "number": "VOL-1", "covers": ["volunteers", "activities"], "valid_from": "2026-01-01", "valid_to": "2099-12-31"}))).await);
    assert_eq!(
        ok(call(&ctx, &c, "GET", "/api/volunteer-coverage", None).await)["insured"],
        true
    );
    let csv = call(
        &ctx,
        &c,
        "GET",
        "/api/lists/relationships/file?from=2026-01-01&to=2026-12-31&volunteer_engagements=true&format=csv",
        None,
    )
    .await;
    let csv = String::from_utf8_lossy(&csv.raw);
    assert!(
        csv.contains("Bianchi;Paola") && csv.contains("Incarico da volontario"),
        "{csv}"
    );

    // rimborso spese: chiesto da Luca, approvato dal tesoriere, pagato nella distinta coi compensi
    let claim = id(ok(call(&ctx, &l, "POST", &format!("/api/persons/{luca}/expense-claims"), Some(json!({"legal_entity_id": entity,
        "kind": "documented", "description": "Trasferta alla gara di Verona", "amount_cents": 4550, "incurred_on": "2026-10-12"}))).await));
    assert_eq!(
        call(
            &ctx,
            &l,
            "POST",
            &format!("/api/expense-claims/{claim}/decision"),
            Some(json!({"approve": true}))
        )
        .await
        .status,
        403
    );
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/expense-claims/{claim}/decision"),
        Some(json!({"approve": false})),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "staff.invalid",
        "respingere vuole il motivo"
    );
    assert_eq!(
        call(
            &ctx,
            &c,
            "POST",
            &format!("/api/expense-claims/{claim}/decision"),
            Some(json!({"approve": true}))
        )
        .await
        .status,
        204
    );
    let account = id(ok(call(
        &ctx,
        &l,
        "POST",
        &format!("/api/persons/{luca}/payee-account"),
        Some(json!({"iban": "IT42L1234512345123456789012", "holder_name": "Luca Bianchi"})),
    )
    .await));
    assert_eq!(
        call(
            &ctx,
            &c,
            "POST",
            &format!("/api/payee-accounts/{account}/verification"),
            None
        )
        .await
        .status,
        204
    );
    let paid = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payout-batches",
        Some(json!({"legal_entity_id": entity, "execution_date": "2026-11-15"})),
    )
    .await);
    assert_eq!(
        paid["included"].as_array().unwrap().len(),
        5,
        "quattro compensi e il rimborso: {paid}"
    );
    assert_eq!(paid["total_cents"], 4 * 140000 + 4550);
    let mine = ok(call(&ctx, &l, "GET", "/api/expense-claims", None).await);
    assert_eq!(
        (mine.as_array().unwrap().len(), mine[0]["paid"].as_bool()),
        (1, Some(true)),
        "vede i suoi"
    );
    let xml = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/payout-batches/{}/xml", paid["id"].as_str().unwrap()),
        None,
    )
    .await;
    assert!(
        String::from_utf8_lossy(&xml.raw)
            .contains("Rimborso spese Luca Bianchi: Trasferta alla gara di Verona")
    );
}

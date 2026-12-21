//! Staff: incarico con compenso, lettera con presa visione, compenso dal registro, IBAN cifrato
//! verificato dal tesoriere, distinta dei bonifici: un IBAN cambiato e non verificato resta fuori.

use crate::common::{login, setup};
use crate::offers::{call, ok, structure};
use app::models::{LegalEntity, Occurrence};
use app::sql::Fetch as _;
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
    let m = crate::portal::account_for(&ctx, &c, &marco, "marco.staff@example.org").await;
    // l'anteprima: la stessa lettera, senza emettere niente
    let letter_preview = format!("/api/engagements/{em}/letter/preview");
    let preview = call(&ctx, &c, "POST", &letter_preview, None).await;
    assert_eq!(preview.status, 200, "{}", preview.body);
    let page = String::from_utf8_lossy(&preview.raw);
    assert!(
        page.contains("Marco Rossi") && page.contains("25,00 €"),
        "{page}"
    );
    // un modello dell'ente con la nota dell'incarico (lo strumento) e il luogo di nascita
    let mut input = engage(&marco, json!({"kind": "hourly", "amount_cents": 2500}));
    input["note"] = json!("Violino");
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/engagements/{em}"),
        Some(input),
    )
    .await);
    tenancy::run(tenant, async || {
        app::sql::query("update person set birth_place = 'Negrar' where id = $1")
            .bind(marco.parse::<uuid::Uuid>().unwrap())
            .exec()
            .await
    })
    .await
    .unwrap();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/document-templates/lettera-incarico/versions",
        Some(json!({"name": "Lettera d'incarico", "paper": "a4", "parent_code": "carta-intestata",
            "html": "<p>{{ person.full_name }}, nato a {{ person.birth_place }}: corso di {{ engagement.note }}</p>"})),
    )
    .await);
    let page = call(&ctx, &c, "POST", &letter_preview, None).await;
    assert!(
        String::from_utf8_lossy(&page.raw).contains("Marco Rossi, nato a Negrar: corso di Violino"),
        "{}",
        String::from_utf8_lossy(&page.raw)
    );
    let issued = format!("/api/persons/{marco}/issued-documents");
    assert_eq!(
        call(&ctx, &c, "GET", &issued, None).await.body,
        json!([]),
        "l'anteprima non emette"
    );
    let reader = crate::members::limited(&ctx, &c, "lettrice", &["person.read"]).await;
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
    let s = crate::portal::account_for(&ctx, &c, &sara, "sara.staff@example.org").await;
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

    // modifica ed eliminazione: un compenso già in una distinta non si tocca, né il suo incarico
    let unpaid = unpaid.as_array().unwrap().clone();
    let of = |e: &str| {
        unpaid.iter().find(|x| x["engagement_id"] == e).unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let (sara_october, marco_november) = (of(&es), of(&em));
    let all = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/compensations?person_id={marco}"),
        None,
    )
    .await);
    let paid_october = all
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["payout_batch_id"].is_string())
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let paid_url = format!("/api/compensations/{paid_october}");
    let change =
        json!({"period_start": "2026-10-01", "period_end": "2026-10-31", "amount_cents": 1});
    for r in [
        call(&ctx, &c, "PUT", &paid_url, Some(change.clone())).await,
        call(&ctx, &c, "DELETE", &paid_url, None).await,
        call(&ctx, &c, "DELETE", &format!("/api/engagements/{em}"), None).await,
    ] {
        assert_eq!(
            (r.status.as_u16(), &r.body["error"]["code"]),
            (409, &json!("staff.paid"))
        );
    }
    let sara_url = format!("/api/compensations/{sara_october}");
    assert_eq!(
        call(&ctx, &c, "PUT", &sara_url, Some(change)).await.status,
        204
    );
    let amount = |rows: serde_json::Value, id: &str| {
        rows.as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == id)
            .unwrap()["amount_cents"]
            .clone()
    };
    let rows = ok(call(&ctx, &c, "GET", "/api/compensations?unpaid=true", None).await);
    assert_eq!(amount(rows, &sara_october), 1);
    // senza importo torna quello del registro: due lezioni a 20 €
    let recount = json!({"period_start": "2026-10-01", "period_end": "2026-10-31"});
    assert_eq!(
        call(&ctx, &c, "PUT", &sara_url, Some(recount)).await.status,
        204
    );
    let rows = ok(call(&ctx, &c, "GET", "/api/compensations?unpaid=true", None).await);
    assert_eq!(amount(rows, &sara_october), 4000);
    assert_eq!(
        call(
            &ctx,
            &reader,
            "DELETE",
            &format!("/api/compensations/{marco_november}"),
            None
        )
        .await
        .status,
        403
    );
    assert_eq!(
        call(
            &ctx,
            &c,
            "DELETE",
            &format!("/api/compensations/{marco_november}"),
            None
        )
        .await
        .status,
        204
    );

    // l'incarico di Sara: si legge, si modifica col modulo della creazione, si elimina coi compensi
    let sara_engagement = format!("/api/engagements/{es}");
    let shown = ok(call(&ctx, &c, "GET", &sara_engagement, None).await);
    assert_eq!(
        (
            shown["person_name"].as_str(),
            shown["rate"]["amount_cents"].as_i64()
        ),
        (Some("Sara Rossi"), Some(2000))
    );
    let mut edited = engage(&sara, json!({"kind": "flat", "amount_cents": 50000}));
    edited["valid_to"] = json!("2027-06-30");
    assert_eq!(
        call(&ctx, &c, "PUT", &sara_engagement, Some(edited))
            .await
            .status,
        204
    );
    let shown = ok(call(&ctx, &c, "GET", &sara_engagement, None).await);
    assert_eq!(
        (shown["rate"]["kind"].as_str(), shown["valid_to"].as_str()),
        (Some("flat"), Some("2027-06-30"))
    );
    assert_eq!(
        call(&ctx, &reader, "DELETE", &sara_engagement, None)
            .await
            .status,
        403
    );
    assert_eq!(
        call(&ctx, &c, "DELETE", &sara_engagement, None)
            .await
            .status,
        204
    );
    assert_eq!(
        call(&ctx, &c, "GET", &sara_engagement, None).await.status,
        404
    );
    assert_eq!(
        call(&ctx, &c, "DELETE", &sara_engagement, None)
            .await
            .status,
        404
    );
    let unpaid = ok(call(&ctx, &c, "GET", "/api/compensations?unpaid=true", None).await);
    assert_eq!(unpaid, json!([]), "via anche il compenso di Sara");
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
    let l = crate::portal::account_for(&ctx, &c, &luca, "luca.allenatore@example.org").await;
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
    // una polizza si modifica con il modulo della registrazione e si elimina
    let wrong = id(ok(call(&ctx, &c, "POST", "/api/insurance-policies", Some(json!({"legal_entity_id": entity, "insurer": "Sbagliata",
        "number": "X", "covers": ["members"], "valid_from": "2026-01-01", "valid_to": "2026-01-31"}))).await));
    let policy_url = format!("/api/insurance-policies/{wrong}");
    assert_eq!(call(&ctx, &c, "PUT", &policy_url, Some(json!({"legal_entity_id": entity, "insurer": "Assicura",
        "number": "VOL-0", "covers": ["volunteers"], "valid_from": "2025-01-01", "valid_to": "2025-12-31"}))).await.status, 204);
    let policies = ok(call(&ctx, &c, "GET", "/api/insurance-policies", None).await);
    assert_eq!(
        (
            policies[0]["number"].as_str(),
            policies[0]["covers"][0].as_str()
        ),
        (Some("VOL-0"), Some("volunteers"))
    );
    assert_eq!(call(&ctx, &c, "PUT", &policy_url, Some(json!({"legal_entity_id": entity, "insurer": "Assicura",
        "number": "VOL-0", "covers": ["volontari"], "valid_from": "2025-01-01", "valid_to": "2025-12-31"}))).await.body["error"]["code"], "staff.invalid");
    assert_eq!(
        call(&ctx, &c, "DELETE", &policy_url, None).await.status,
        204
    );
    assert_eq!(
        call(&ctx, &c, "DELETE", &policy_url, None).await.status,
        404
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
    let claim_body = |description: &str, amount: i64| {
        json!({"legal_entity_id": entity, "kind": "documented", "description": description,
        "amount_cents": amount, "incurred_on": "2026-10-12"})
    };
    let claim = id(ok(call(
        &ctx,
        &l,
        "POST",
        &format!("/api/persons/{luca}/expense-claims"),
        Some(claim_body("Trasferta a Verona", 4000)),
    )
    .await));
    // la segreteria lo corregge prima di decidere; un altro, chiesto per sbaglio, si elimina
    let claim_url = format!("/api/expense-claims/{claim}");
    assert_eq!(
        call(&ctx, &l, "PUT", &claim_url, Some(claim_body("x", 1)))
            .await
            .status,
        403
    );
    assert_eq!(
        call(
            &ctx,
            &c,
            "PUT",
            &claim_url,
            Some(claim_body("Trasferta alla gara di Verona", 4550))
        )
        .await
        .status,
        204
    );
    assert_eq!(
        call(&ctx, &c, "PUT", &claim_url, Some(claim_body("Zero", 0)))
            .await
            .body["error"]["code"],
        "staff.invalid"
    );
    let twice = id(ok(call(
        &ctx,
        &l,
        "POST",
        &format!("/api/persons/{luca}/expense-claims"),
        Some(claim_body("Doppione", 100)),
    )
    .await));
    assert_eq!(
        call(
            &ctx,
            &c,
            "DELETE",
            &format!("/api/expense-claims/{twice}"),
            None
        )
        .await
        .status,
        204
    );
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
    // approvato e poi modificato, torna da approvare, senza la decisione di prima
    assert_eq!(
        call(
            &ctx,
            &c,
            "PUT",
            &claim_url,
            Some(claim_body("Trasferta alla gara di Verona", 4550))
        )
        .await
        .status,
        204
    );
    let claims = ok(call(&ctx, &c, "GET", "/api/expense-claims", None).await);
    let edited = claims
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == claim.as_str())
        .unwrap();
    assert_eq!(
        (edited["status"].as_str(), &edited["rejection_reason"]),
        (Some("submitted"), &json!(null))
    );
    assert_eq!(
        call(
            &ctx,
            &c,
            "POST",
            &format!("{claim_url}/decision"),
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
    // pagato, non si tocca più
    for r in [
        call(&ctx, &c, "PUT", &claim_url, Some(claim_body("Dopo", 10))).await,
        call(&ctx, &c, "DELETE", &claim_url, None).await,
    ] {
        assert_eq!(
            (r.status.as_u16(), &r.body["error"]["code"]),
            (409, &json!("staff.paid"))
        );
    }
}

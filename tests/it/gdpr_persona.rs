//! Diritti dell'interessato: l'esportazione dei dati di una persona porta la scheda e ogni riga
//! che la nomina; l'anonimizzazione toglie i dati personali e cancella documenti, note e messaggi,
//! ma conserva contabilità, ricevute e iscrizioni legate a una scheda anonima.

use crate::common::{login, send_raw, setup};
use crate::offerte::{call, ok, structure};
use serde_json::{Value, json};
use uuid::Uuid;

#[laravel::test]
async fn esportazione_e_anonimizzazione_di_una_persona(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let mamma = ok(call(&ctx, &c, "POST", "/api/persons", Some(json!({"first_name": "Laura", "last_name": "Bianchi",
        "tax_code": "BNCLRA12P45L781R", "email": "laura.bianchi@example.org", "phone": "+39 333 1234567",
        "street": "Via Roma 1", "city": "Sona"}))).await)["id"].as_str().unwrap().to_owned();
    let figlio = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Bianchi",
        "birth_date": "2016-04-02"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mamma, "ward_id": figlio, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{mamma}/notes"),
        Some(json!({"body": "Preferisce essere chiamata dopo le 18", "visibility": "staff"})),
    )
    .await);
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "nuoto", "name": "Nuoto",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(json!([{"code": "quota", "label": "Quota",
        "amount_cents": 9000, "revenue_nature": "specific_consideration"}])),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": mamma})),
    )
    .await);
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{mamma}/charges"),
        None,
    )
    .await);
    let installments: Vec<Value> = charges[0]["installments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].clone())
        .collect();
    let paid = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": mamma, "method": "cash",
        "amount_cents": 9000, "received_on": "2026-11-02", "installment_ids": installments})),
    )
    .await);
    assert!(paid["receipt"]["number"].is_string());

    // esportazione: scheda e righe collegate, senza segreti
    let export = send_raw(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!("/api/persons/{mamma}/data-export"),
        Some(&c),
        vec![],
    )
    .await;
    assert_eq!(export.status, 200);
    let data: Value = serde_json::from_slice(&export.raw).unwrap();
    assert_eq!(data["person"]["tax_code"], "BNCLRA12P45L781R");
    for key in [
        "guardianship.guardian_id",
        "person_note.person_id",
        "enrollment.person_id",
        "charge.person_id",
        "payment.payer_person_id",
    ] {
        assert!(
            data["related"][key].is_array(),
            "{key} in {}",
            data["related"]
        );
    }
    assert!(!export.raw.windows(13).any(|w| w == b"password_hash"));

    // anonimizzazione: conferma col nome, poi irreversibile
    let wrong = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{mamma}/anonymize"),
        Some(json!({"confirm_name": "Laura"})),
    )
    .await;
    assert_eq!(wrong.body["error"]["code"], "person.erase_not_confirmed");
    let report = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{mamma}/anonymize"),
        Some(json!({"confirm_name": " laura  BIANCHI "})),
    )
    .await);
    assert_eq!(report["deleted"]["person_note"], 1, "{report}");
    for kept in ["charge", "payment", "enrollment", "guardianship"] {
        assert!(
            report["retained"][kept].as_i64().unwrap_or(0) >= 1,
            "{kept} conservato: {report}"
        );
    }
    let tenant: Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    let row: (String, Option<String>, Option<String>, Option<String>, Option<String>) = sqlx::query_as(
        "select first_name || ' ' || last_name, tax_code, email, phone, street from person where id = $1::uuid")
        .bind(&mamma).fetch_one(&mut *tx).await.unwrap();
    assert!(row.0.starts_with("Persona anonima "), "{}", row.0);
    assert_eq!((row.1, row.2, row.3, row.4), (None, None, None, None));
    let receipts: i64 = sqlx::query_scalar("select count(*) from fiscal_document")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(
        receipts, 1,
        "la ricevuta resta per l'obbligo di conservazione"
    );
    let traces: i64 = sqlx::query_scalar(
        // la ricevuta resta per legge con i dati dentro, e con lei la sua riga di audit
        "select count(*) from audit_log where concat(before::text, after::text) ilike '%BNCLRA12P45L781R%'
           and entity <> 'fiscal_document'",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(traces, 0, "l'audit non tiene più i dati della persona");
    tx.rollback().await.unwrap();
    // il figlio non si tocca
    let leo = ok(call(&ctx, &c, "GET", &format!("/api/persons/{figlio}"), None).await);
    assert_eq!(leo["first_name"], "Leo");
}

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

#[laravel::test]
async fn anonimizzazione_dei_contatti(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let bea = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Bea", "last_name": "Conti"})),
    )
    .await));
    let comune = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Comune di Sona"})),
    )
    .await));
    let altra = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ugo", "last_name": "Neri"})),
    )
    .await));
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/contact-points",
        Some(json!({"kind": "email", "value": "bea@example.org", "person_id": bea})),
    )
    .await);
    let solo = id(ok(call(&ctx, &c, "POST", "/api/contact-logs", Some(json!({"channel": "phone", "subject": "Solo lei", "persons": [bea], "organizations": []}))).await));
    let con_comune = id(ok(call(&ctx, &c, "POST", "/api/contact-logs", Some(json!({"channel": "phone", "subject": "Lei e Comune", "persons": [bea], "organizations": [comune]}))).await));
    let registrato = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/contact-logs",
        Some(json!({"channel": "phone", "subject": "Registrato da lei",
        "by_person_id": bea, "persons": [altra], "organizations": []})),
    )
    .await));
    let task = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/tasks",
        Some(
            json!({"title": "Contattare @Bea Conti", "description": "Chiedere a @Bea Conti",
        "assignees": [bea], "persons": [bea], "organizations": []}),
        ),
    )
    .await));
    let tenant: Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    sqlx::query("update task set closed_by_person_id = $1::uuid where id = $2::uuid")
        .bind(&bea)
        .bind(&task)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{bea}/anonymize"),
        Some(json!({"confirm_name": "Bea Conti"})),
    )
    .await);

    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    let c0: i64 =
        sqlx::query_scalar("select count(*) from contact_point where person_id = $1::uuid")
            .bind(&bea)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    assert_eq!(c0, 0);
    let c1: i64 = sqlx::query_scalar("select count(*) from contact_log where id = $1::uuid")
        .bind(&solo)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(c1, 0, "il contatto solo con lei sparisce");
    let parties: Vec<(Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
        "select person_id, organization_id from contact_log_party where contact_log_id = $1::uuid",
    )
    .bind(&con_comune)
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    assert_eq!(parties.len(), 1, "resta il solo Comune: {parties:?}");
    assert_eq!(parties[0].1.map(|u| u.to_string()), Some(comune.clone()));
    let by: Option<Uuid> =
        sqlx::query_scalar("select by_person_id from contact_log where id = $1::uuid")
            .bind(&registrato)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    assert_eq!(by, None);
    let (title, description, closed_by): (String, Option<String>, Option<Uuid>) = sqlx::query_as(
        "select title, description, closed_by_person_id from task where id = $1::uuid",
    )
    .bind(&task)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let short = &bea.replace('-', "")[..8];
    assert_eq!(title, format!("Contattare @Persona anonima {short}"));
    assert_eq!(
        description.as_deref(),
        Some(format!("Chiedere a @Persona anonima {short}").as_str())
    );
    assert_eq!(closed_by, None);
    let traces: i64 = sqlx::query_scalar(
        "select count(*) from audit_log
         where entity in ('contact_point', 'contact_log_party', 'task_assignee', 'task_contact', 'task', 'contact_log')
           and concat(before::text, after::text) like '%' || $1 || '%'")
        .bind(&bea).fetch_one(&mut *tx).await.unwrap();
    assert_eq!(traces, 0, "l'audit non tiene più il suo id");
    let names: i64 = sqlx::query_scalar(
        "select count(*) from audit_log where entity in ('task', 'contact_log', 'contact_point')
           and (before::text like '%Bea Conti%' or after::text like '%Bea Conti%'
             or before::text like '%Solo lei%' or after::text like '%Solo lei%')",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!(
        names, 0,
        "l'audit non tiene più il suo nome né i contatti cancellati"
    );
    tx.rollback().await.unwrap();
}

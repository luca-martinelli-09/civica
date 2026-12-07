//! Diritti dell'interessato: l'esportazione dei dati di una persona porta la scheda e ogni riga
//! che la nomina; l'anonimizzazione toglie i dati personali e cancella documenti, note e messaggi,
//! ma conserva contabilità, ricevute e iscrizioni legate a una scheda anonima.

use crate::common::{login, send_raw, setup};
use crate::offerte::{call, ok, structure};
use app::models::Task;
use app::sql::{self, Fetch as _};
use app::tenancy;
use laravel::db::values;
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
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        let row: (String, Option<String>, Option<String>, Option<String>, Option<String>) = sql::query(
            "select first_name || ' ' || last_name, tax_code, email, phone, street from person where id = $1::uuid")
            .bind(&mamma).one().await?;
        assert!(row.0.starts_with("Persona anonima "), "{}", row.0);
        assert_eq!((row.1, row.2, row.3, row.4), (None, None, None, None));
        let receipts: i64 = sql::query("select count(*) from fiscal_document")
            .scalar_one().await?;
        assert_eq!(
            receipts, 1,
            "la ricevuta resta per l'obbligo di conservazione"
        );
        let traces: i64 = sql::query(
            // la ricevuta resta per legge con i dati dentro, e con lei la sua riga di audit
            "select count(*) from audit_log where concat(before::text, after::text) ilike '%BNCLRA12P45L781R%'
               and entity <> 'fiscal_document'",
        )
        .scalar_one().await?;
        assert_eq!(traces, 0, "l'audit non tiene più i dati della persona");
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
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
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        Task::query()
            .filter(Task::id.eq(task.parse::<Uuid>().unwrap()))
            .update_values(values! { closed_by_person_id: bea.parse::<Uuid>().unwrap() })
            .await?;
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{bea}/anonymize"),
        Some(json!({"confirm_name": "Bea Conti"})),
    )
    .await);

    tenancy::run(tenant, async || {
        let c0: i64 =
            sql::query("select count(*) from contact_point where person_id = $1::uuid")
                .bind(&bea)
                .scalar_one().await?;
        assert_eq!(c0, 0);
        let c1: i64 = sql::query("select count(*) from contact_log where id = $1::uuid")
            .bind(&solo)
            .scalar_one().await?;
        assert_eq!(c1, 0, "il contatto solo con lei sparisce");
        let parties: Vec<(Option<Uuid>, Option<Uuid>)> = sql::query(
            "select person_id, organization_id from contact_log_party where contact_log_id = $1::uuid",
        )
        .bind(&con_comune)
        .all().await?;
        assert_eq!(parties.len(), 1, "resta il solo Comune: {parties:?}");
        assert_eq!(parties[0].1.map(|u| u.to_string()), Some(comune.clone()));
        let by: Option<Uuid> =
            sql::query("select by_person_id from contact_log where id = $1::uuid")
                .bind(&registrato)
                .scalar_one().await?;
        assert_eq!(by, None);
        let (title, description, closed_by): (String, Option<String>, Option<Uuid>) = sql::query(
            "select title, description, closed_by_person_id from task where id = $1::uuid",
        )
        .bind(&task)
        .one().await?;
        let short = &bea.replace('-', "")[..8];
        assert_eq!(title, format!("Contattare @Persona anonima {short}"));
        assert_eq!(
            description.as_deref(),
            Some(format!("Chiedere a @Persona anonima {short}").as_str())
        );
        assert_eq!(closed_by, None);
        let traces: i64 = sql::query(
            "select count(*) from audit_log
             where entity in ('contact_point', 'contact_log_party', 'task_assignee', 'task_contact', 'task', 'contact_log')
               and concat(before::text, after::text) like '%' || $1 || '%'")
            .bind(&bea).scalar_one().await?;
        assert_eq!(traces, 0, "l'audit non tiene più il suo id");
        let names: i64 = sql::query(
            "select count(*) from audit_log where entity in ('task', 'contact_log', 'contact_point')
               and (before::text like '%Bea Conti%' or after::text like '%Bea Conti%'
                 or before::text like '%Solo lei%' or after::text like '%Solo lei%')",
        )
        .scalar_one().await?;
        assert_eq!(
            names, 0,
            "l'audit non tiene più il suo nome né i contatti cancellati"
        );
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0";

async fn export(ctx: &crate::common::Ctx, c: &str, id: &str) -> Vec<u8> {
    let path = format!("/api/persons/{id}/data-export");
    send_raw(&ctx.app, "GET", &ctx.a, &path, Some(c), vec![])
        .await
        .raw
}

async fn photo_rows(person: &str) -> Vec<String> {
    sql::query("select path from media where model_id = $1::uuid")
        .bind(person)
        .scalar_all()
        .await
        .unwrap()
}

#[laravel::test]
async fn la_foto_nell_esportazione_e_via_con_l_anonimizzazione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ada", "last_name": "Neri"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let data: Value = serde_json::from_slice(&export(&ctx, &c, &id).await).unwrap();
    assert!(data["person"]["photo"].is_null(), "{}", data["person"]);

    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    let owner: Uuid = id.parse().unwrap();
    let path = tenancy::run(tenant, async || {
        let m = app::actions::media::add(
            app::actions::media::Collection::PersonPhoto,
            owner,
            "a.png",
            PNG,
            None,
            false,
            None,
        )
        .await?;
        Ok::<_, app::error::AppError>(m.path)
    })
    .await
    .unwrap();
    let data: Value = serde_json::from_slice(&export(&ctx, &c, &id).await).unwrap();
    let expected = format!(
        "data:image/png;base64,{}",
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, PNG)
    );
    assert_eq!(data["person"]["photo"], expected);

    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{id}/anonymize"),
        Some(json!({"confirm_name": "Ada Neri"})),
    )
    .await);
    let rows = tenancy::run(tenant, async || {
        Ok::<_, laravel::Error>(photo_rows(&id).await)
    })
    .await
    .unwrap();
    assert!(rows.is_empty(), "la foto esce con l'anonimizzazione");
    assert!(
        !laravel::storage::exists(&path).await.unwrap(),
        "e il file dal disco"
    );
    // una seconda volta non è un errore e non lascia righe
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{id}/anonymize"),
        Some(json!({"confirm_name": format!("Persona anonima {}", &id.replace('-', "")[..8])})),
    )
    .await);
    let rows = tenancy::run(tenant, async || {
        Ok::<_, laravel::Error>(photo_rows(&id).await)
    })
    .await
    .unwrap();
    assert!(rows.is_empty());
}

#[laravel::test]
async fn l_esportazione_regge_a_un_file_mancante(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ugo", "last_name": "Neri"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let owner: Uuid = id.parse().unwrap();
    let path = tenancy::run(ctx.tenant(&ctx.a).await, async || {
        let m = app::actions::media::add(
            app::actions::media::Collection::PersonPhoto,
            owner,
            "a.png",
            PNG,
            None,
            false,
            None,
        )
        .await?;
        Ok::<_, app::error::AppError>(m.path)
    })
    .await
    .unwrap();
    laravel::storage::delete(&path).await.unwrap();
    let res = send_raw(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!("/api/persons/{id}/data-export"),
        Some(&c),
        vec![],
    )
    .await;
    assert_eq!(res.status, 200);
    let data: Value = serde_json::from_slice(&res.raw).unwrap();
    assert!(data["person"]["photo"].is_null());
    assert_eq!(data["person"]["first_name"], "Ugo");
}

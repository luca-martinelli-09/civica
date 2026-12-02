//! Richieste di documenti dal portale: la mamma chiede l'attestato di frequenza del figlio, la
//! segreteria lo approva e il documento nato dal modello si verifica dal QR senza accesso; una
//! richiesta respinta vuole il motivo, e chi è fuori dalla famiglia non può chiedere.

use crate::common::{login, send, setup};
use crate::offerte::{call, ok, person, structure};
use serde_json::{Value, json};

#[laravel::test]
async fn attestato_richiesto_dal_portale_e_verificabile(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "chitarra", "name": "Chitarra",
        "offer_type_id": kind, "section_id": unit, "status": "published",
        "starts_on": "2026-01-01", "ends_on": "2026-12-31"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mom = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Lia", "last_name": "Rizzi",
        "birth_date": "1985-02-02", "email": "lia.rizzi@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kid = person(&ctx, &c, "Nico", "2015-03-03").await;
    ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mom, "ward_id": kid, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    let enrollment = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": kid})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let tenant: uuid::Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    sqlx::query("update enrollment set status = 'active' where id = $1::uuid")
        .bind(&enrollment)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let m = crate::portale::account_for(&ctx, &c, &mom, "lia.rizzi@example.org").await;
    let mine = ok(call(&ctx, &m, "GET", "/api/portal/document-requests", None).await);
    assert_eq!(mine["enrollments"][0]["enrollment_id"], enrollment.as_str());
    // chi è fuori dalla famiglia non chiede per il figlio
    let other = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ivo", "last_name": "Estraneo",
        "email": "ivo.estraneo@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let o = crate::portale::account_for(&ctx, &c, &other, "ivo.estraneo@example.org").await;
    let r = call(
        &ctx,
        &o,
        "POST",
        "/api/portal/document-requests",
        Some(json!({"enrollment_id": enrollment})),
    )
    .await;
    assert_eq!(r.status, 404);

    let ask = |purpose: &'static str| {
        let (ctx, m, enrollment) = (&ctx, &m, &enrollment);
        async move {
            ok(call(
                ctx,
                m,
                "POST",
                "/api/portal/document-requests",
                Some(json!({"enrollment_id": enrollment, "purpose": purpose})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let first = ask("per la scuola").await;
    let second = ask("per la palestra").await;
    let open = ok(call(
        &ctx,
        &c,
        "GET",
        "/api/document-requests?status=requested",
        None,
    )
    .await);
    assert_eq!(open.as_array().unwrap().len(), 2);
    assert_eq!(open[0]["offer_name"], "Chitarra");

    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/document-requests/{first}/decision"),
        Some(json!({"approve": true, "reason": null})),
    )
    .await);
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/document-requests/{second}/decision"),
        Some(json!({"approve": false, "reason": null})),
    )
    .await;
    assert_eq!(r.status, 400, "per respingere serve il motivo");
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/document-requests/{second}/decision"),
        Some(json!({"approve": false, "reason": "manca la frequenza minima"})),
    )
    .await);
    // decisa una volta sola
    let again = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/document-requests/{first}/decision"),
        Some(json!({"approve": true, "reason": null})),
    )
    .await;
    assert_eq!(again.status, 404);

    let mine = ok(call(&ctx, &m, "GET", "/api/portal/document-requests", None).await);
    let done = mine["requests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == first.as_str())
        .unwrap()
        .clone();
    assert_eq!(done["status"], "approved");
    let document = done["issued_document_id"].as_str().unwrap();
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    let (code, data): (String, Value) =
        sqlx::query_as("select verification_code, data from issued_document where id = $1::uuid")
            .bind(document)
            .fetch_one(&mut *tx)
            .await
            .unwrap();
    let mails: Vec<String> = sqlx::query_scalar(
        "select template from message where recipient = 'lia.rizzi@example.org' and template like 'document-request-%' order by queued_at",
    )
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    tx.rollback().await.unwrap();
    assert_eq!(data["enrollment"]["offer"], "Chitarra");
    assert_eq!(data["purpose"], "(per la scuola)");
    assert!(
        data["document"]["verify_url"]
            .as_str()
            .unwrap()
            .ends_with(&format!("/verifica/{code}"))
    );
    assert!(
        data["document"]["qr_svg"]
            .as_str()
            .unwrap()
            .starts_with("<?xml")
            || data["document"]["qr_svg"]
                .as_str()
                .unwrap()
                .contains("<svg")
    );
    assert_eq!(
        mails,
        ["document-request-ready", "document-request-rejected"]
    );

    // la verifica pubblica dal QR, senza accesso
    let check = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!("/api/public/documents/{code}"),
        None,
        None,
    )
    .await;
    assert_eq!(check.status, 200, "{}", check.body);
    assert_eq!(check.body["title"], "Attestato di frequenza");
}

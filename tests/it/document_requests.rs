//! Richieste di documenti dal portale: la mamma chiede l'attestato di frequenza del figlio, la
//! segreteria lo approva e il documento nato dal modello si verifica dal QR senza accesso; una
//! richiesta respinta vuole il motivo, e chi è fuori dalla famiglia non può chiedere.

use crate::common::{login, send, setup};
use crate::offers::{call, ok, person, structure};
use app::models::{Enrollment, IssuedDocument};
use app::sql::{self, Fetch as _};
use app::tenancy;
use laravel::db::values;
use serde_json::{Value, json};
use uuid::Uuid;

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
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        Enrollment::query()
            .filter(Enrollment::id.eq(enrollment.parse::<Uuid>().unwrap()))
            .update_values(values! { status: "active" })
            .await
    })
    .await
    .unwrap();

    let m = crate::portal::account_for(&ctx, &c, &mom, "lia.rizzi@example.org").await;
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
    let o = crate::portal::account_for(&ctx, &c, &other, "ivo.estraneo@example.org").await;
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
    .await)["items"]
        .clone();
    assert_eq!(open.as_array().unwrap().len(), 2);
    assert_eq!(open[0]["offer_name"], "Chitarra");
    // a pagine, con i filtri dell'API (Richieste)
    let get = |q: &'static str| {
        let (ctx, c) = (&ctx, c.clone());
        async move { call(ctx, &c, "GET", &format!("/api/document-requests?{q}"), None).await }
    };
    let second_page = ok(get("per_page=1&page=2&kind=attendance_certificate").await);
    assert_eq!(
        (
            second_page["items"].as_array().unwrap().len(),
            second_page["total"].as_i64()
        ),
        (1, Some(2))
    );
    assert_eq!(ok(get("kind=tax_summary").await)["total"], 0);
    assert_eq!(ok(get("q=nessuno").await)["total"], 0);
    assert_eq!(ok(get("from=2000-01-01&sort=-date").await)["total"], 2);
    assert_eq!(get("sort=eta").await.status, 400);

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
    let (code, data, mails): (String, Value, Vec<String>) = tenancy::run(tenant, async || {
        let issued = IssuedDocument::find_or_fail(document.parse::<Uuid>().unwrap()).await?;
        let mails: Vec<String> = sql::query(
            "select template from message where recipient = 'lia.rizzi@example.org' and template like 'document-request-%' order by queued_at",
        )
        .scalar_all()
        .await?;
        Ok::<_, laravel::Error>((issued.verification_code, issued.data, mails))
    })
    .await
    .unwrap();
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

    // in blocco: respinte tutte con lo stesso motivo, le già decise si saltano
    let third = ask("per il comune").await;
    let fourth = ask("per la parrocchia").await;
    let bulk = |body: Value| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            call(
                ctx,
                &c,
                "POST",
                "/api/document-requests/decisions",
                Some(body),
            )
            .await
        }
    };
    let no_reason = bulk(json!({"request_ids": [third], "approve": false})).await;
    assert_eq!(no_reason.status, 400);
    let out = ok(bulk(json!({"request_ids": [third, fourth, first, third],
        "approve": false, "reason": "doppione"}))
    .await);
    assert_eq!(out["done"], json!([third, fourth]));
    assert_eq!(
        out["skipped"],
        json!([{"id": first, "reason": "not_found"}])
    );
    assert_eq!(
        ok(get("status=requested").await)["total"],
        0,
        "nessuna richiesta resta aperta"
    );
}

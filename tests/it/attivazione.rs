//! Attivazione self-service: un ente nuovo si iscrive dal sito, entra nel suo back-office e incassa
//! la prima quota con la ricevuta; indirizzi presi o riservati e iscrizioni senza DPA non passano.

use crate::common::{Ctx, login, send, setup};
use serde_json::{Value, json};

async fn on(
    ctx: &Ctx,
    slug: &str,
    c: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> Value {
    let r = send(&ctx.app, method, slug, path, Some(c), body).await;
    assert!(
        r.status.is_success(),
        "{method} {path}: {} {}",
        r.status,
        r.body
    );
    r.body
}

#[laravel::test]
async fn ente_nuovo_si_attiva_e_incassa_la_prima_quota(app: laravel::Application) {
    let ctx = setup(&app).await;
    let slug = format!("coro-{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
    let form = |slug: &str, dpa: bool| {
        json!({"name": "Coro Voci di Valle", "slug": slug, "legal_form": "aps", "tax_code": "01234567897",
               "first_name": "Marta", "last_name": "Direttrice", "email": "marta@coro.example",
               "password": "una-password-lunga", "accept_dpa": dpa})
    };
    let post = |body: Value| async {
        send(
            &ctx.app,
            "POST",
            &ctx.a,
            "/api/platform/signup",
            None,
            Some(body),
        )
        .await
    };
    assert_eq!(post(form(&slug, false)).await.status, 400, "senza DPA");
    assert_eq!(post(form("console", true)).await.status, 400, "riservato");
    let made = post(form(&slug, true)).await;
    assert_eq!(made.status, 201, "{}", made.body);
    assert!(made.body["login_url"].as_str().unwrap().contains(&slug));
    assert_eq!(post(form(&slug, true)).await.status, 409, "indirizzo preso");

    let (status, dpa): (String, Option<String>) =
        sqlx::query_as("select status, dpa_version from platform.tenant where slug = $1")
            .bind(&slug)
            .fetch_one(&ctx.owner)
            .await
            .unwrap();
    assert_eq!(
        (status.as_str(), dpa.as_deref()),
        ("active", Some(app::actions::signups::DPA_VERSION))
    );
    // shortcut: il test non configura la verifica in due passaggi che l'ente nuovo richiede allo staff
    sqlx::query("update platform.tenant set require_staff_2fa = false where slug = $1")
        .bind(&slug)
        .execute(&ctx.owner)
        .await
        .unwrap();

    let c = login(&ctx.app, &slug, "marta@coro.example", "una-password-lunga")
        .await
        .session_cookie
        .expect("l'amministratrice entra");
    let structure = on(&ctx, &slug, &c, "GET", "/api/structure", None).await;
    let entity = structure["legal_entities"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let unit = on(
        &ctx,
        &slug,
        &c,
        "POST",
        "/api/units",
        Some(json!({"code": "coro", "name": "Coro",
        "legal_entity_id": entity, "active": true})),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kind = on(
        &ctx,
        &slug,
        &c,
        "POST",
        "/api/offer-types",
        Some(json!({"code": "corso", "name": "Corso",
        "delivery": "group"})),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let offer = on(
        &ctx,
        &slug,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "coro-2027", "name": "Coro 2027",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    on(
        &ctx,
        &slug,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(json!([{"code": "quota",
        "label": "Quota", "amount_cents": 12000, "revenue_nature": "specific_consideration"}])),
    )
    .await;
    let singer = on(
        &ctx,
        &slug,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Lia",
        "last_name": "Soprano", "birth_date": "1995-05-05"})),
    )
    .await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    on(
        &ctx,
        &slug,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": singer})),
    )
    .await;
    let charges = on(
        &ctx,
        &slug,
        &c,
        "GET",
        &format!("/api/persons/{singer}/charges"),
        None,
    )
    .await;
    let installments: Vec<Value> = charges[0]["installments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].clone())
        .collect();
    let paid = on(&ctx, &slug, &c, "POST", "/api/payments", Some(json!({"payer_person_id": singer, "method": "cash",
        "amount_cents": 12000, "received_on": app::tenancy::today_offline(), "installment_ids": installments}))).await;
    assert_eq!(
        paid["receipt"]["number"]
            .as_str()
            .unwrap()
            .split('/')
            .nth(1),
        Some("0001"),
        "{paid}"
    );
}

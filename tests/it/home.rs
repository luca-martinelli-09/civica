//! Home a widget: il maestro vede le lezioni di oggi, la segreteria i suoi da fare; l'ordine e la
//! scelta dei widget restano dell'utente.

use crate::common::{login, setup};
use crate::offerte::{call, ok, structure};
use serde_json::json;

#[laravel::test]
async fn il_maestro_vede_le_lezioni_e_la_segreteria_i_da_fare(app: laravel::Application) {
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
        Some(json!({"code": "violino", "name": "Violino",
        "offer_type_id": kind, "section_id": unit, "status": "published",
        "starts_on": "2026-01-01", "ends_on": "2026-12-31"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let paolo = ok(call(&ctx, &c, "POST", "/api/persons",
        Some(json!({"first_name": "Paolo", "last_name": "Maestro", "email": "paolo.maestro@example.org"}))).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();

    // una lezione oggi, una ieri da registrare e una domani
    let tenant: uuid::Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    for offset in ["23 hours 10 minutes", "-1 day", "1 day"] {
        sqlx::query(
            "insert into occurrence (offer_id, origin, starts_at, ends_at, staff_person_id)
             select $1::uuid, 'extra', d, d + interval '45 minutes', $2::uuid
             from (select date_trunc('day', now() at time zone 'Europe/Rome') at time zone 'Europe/Rome'
                          + interval '1 minute' + $3::interval as d) x",
        )
        .bind(&offer)
        .bind(&paolo)
        .bind(offset)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    // un rimborso da approvare per la segreteria
    tx.commit().await.unwrap();
    let entity = ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(&ctx, &c, "POST", &format!("/api/persons/{paolo}/expense-claims"), Some(json!({"legal_entity_id": entity,
        "kind": "documented", "description": "Corde", "amount_cents": 1500, "incurred_on": "2026-10-01"}))).await);

    let p = crate::portale::account_for(&ctx, &c, &paolo, "paolo.maestro@example.org").await;
    let home = ok(call(&ctx, &p, "GET", "/api/home", None).await);
    assert_eq!(home["widgets"][0], "lessons", "{home}");
    assert_eq!(
        home["lessons"].as_array().unwrap().len(),
        1,
        "solo quella di oggi"
    );
    assert_eq!(home["lessons"][0]["offer_name"], "Violino");
    let todos = home["todos"].as_array().unwrap();
    assert_eq!(todos.len(), 1, "{todos:?}");
    assert_eq!(
        (todos[0]["code"].as_str(), todos[0]["count"].as_i64()),
        (Some("to_record"), Some(1))
    );
    assert!(home["payments_today"].is_null());

    // la segreteria: niente lezioni, il rimborso da approvare
    let office = ok(call(&ctx, &c, "GET", "/api/home", None).await);
    assert_eq!(office["widgets"][0], "todos", "{office}");
    assert!(
        office["todos"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["code"] == "claims" && t["count"] == 1)
    );
    assert!(!office["payments_today"].is_null());

    // l'ordine scelto vale solo per chi lo sceglie; null torna al predefinito
    ok(call(
        &ctx,
        &p,
        "PUT",
        "/api/home/layout",
        Some(json!({"widgets": ["portal", "lessons", "nonesiste"]})),
    )
    .await);
    let home = ok(call(&ctx, &p, "GET", "/api/home", None).await);
    assert_eq!(home["widgets"], json!(["portal", "lessons"]));
    assert_eq!(
        ok(call(&ctx, &c, "GET", "/api/home", None).await)["widgets"][0],
        "todos"
    );
    ok(call(
        &ctx,
        &p,
        "PUT",
        "/api/home/layout",
        Some(json!({"widgets": null})),
    )
    .await);
    assert_eq!(
        ok(call(&ctx, &p, "GET", "/api/home", None).await)["widgets"][0],
        "lessons"
    );
}

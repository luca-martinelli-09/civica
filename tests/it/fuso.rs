//! Le date in UTC: le colonne `timestamp` tengono l'ora UTC, come le scrive Laravel, e il giorno o
//! l'ora italiana si calcola in modo esplicito. L'applicazione legge l'ora dal database (`now()`) e
//! da `chrono::Utc::now()`, non da `laravel::now()`: il viaggio nel tempo di Laravel non la sposta,
//! quindi i test passano istanti fissati dove il codice li accetta e misurano lo scarto altrove.

use crate::common::{login, setup};
use crate::offerte::{call, ok, person, structure};
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::json;
use uuid::Uuid;

fn utc(at: &str) -> DateTime<Utc> {
    at.parse().unwrap()
}

/// (a) Una scadenza nata alle 23:30 italiane del 31/12 (22:30 UTC) cade ancora sul 31; mezz'ora
/// dopo la mezzanotte italiana (23:30 UTC) è già il primo gennaio.
#[laravel::test]
async fn una_scadenza_delle_23_30_del_31_dicembre_resta_sul_31(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    structure(&ctx, &c).await;
    let p: Uuid = person(&ctx, &c, "Ada", "1990-01-01").await.parse().unwrap();
    let tenant = ctx.tenant(&ctx.a).await;
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    // il credito dura un mese dal giorno italiano in cui nasce (trigger `prepaid_entry_expiry`)
    let entity: Uuid = sqlx::query_scalar(
        "update legal_entity set credit_validity_months = 1 where code = 'parrocchia' returning id",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let account: Uuid = sqlx::query_scalar(
        "insert into prepaid_account (person_id, legal_entity_id) values ($1, $2) returning id",
    )
    .bind(p)
    .bind(entity)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    let mut expiry = async |at: DateTime<Utc>| -> NaiveDate {
        sqlx::query_scalar(
            "insert into prepaid_entry (prepaid_account_id, amount_cents, origin, at)
             values ($1, 1000, 'manual', $2) returning expires_on",
        )
        .bind(account)
        .bind(at)
        .fetch_one(&mut *tx)
        .await
        .unwrap()
    };
    assert_eq!(
        expiry(utc("2026-12-31T22:30:00Z")).await,
        NaiveDate::from_ymd_opt(2027, 1, 31).unwrap(),
        "alle 23:30 italiane è ancora il 31"
    );
    assert_eq!(
        expiry(utc("2026-12-31T23:30:00Z")).await,
        NaiveDate::from_ymd_opt(2027, 2, 1).unwrap(),
        "alle 00:30 italiane è già il primo"
    );
}

/// (b) Una lezione settimanale delle 18 che parte il 20/03 resta alle 18 italiane il 03/04, dopo
/// il passaggio all'ora legale (29/03): in UTC passa dalle 17 alle 16.
#[laravel::test]
async fn la_lezione_delle_18_resta_alle_18_dopo_l_ora_legale(app: laravel::Application) {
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
        Some(json!({"code": "coro", "name": "Coro",
        "offer_type_id": kind, "section_id": unit, "status": "published",
        "starts_on": "2026-03-20", "ends_on": "2026-04-05"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(&ctx, &c, "POST", &format!("/api/offers/{offer}/schedules"), Some(json!({
        "dtstart": "2026-03-20T18:00:00", "duration_minutes": 60, "rrule": "FREQ=WEEKLY;BYDAY=FR"}))).await);
    let made = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/occurrences/generation"),
        Some(json!({})),
    )
    .await);
    assert_eq!(made["created"], 3);
    let rows = ok(call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/occurrences?from=2026-03-01T00:00:00Z&to=2026-05-01T00:00:00Z&offer_id={offer}"
        ),
        None,
    )
    .await);
    let starts: Vec<&str> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["starts_at"].as_str().unwrap())
        .collect();
    assert_eq!(
        starts,
        [
            "2026-03-20T17:00:00Z",
            "2026-03-27T17:00:00Z",
            "2026-04-03T16:00:00Z"
        ]
    );
    // nel database c'è l'ora UTC, e in Italia resta sempre alle 18
    let tenant = ctx.tenant(&ctx.a).await;
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    let local: Vec<String> = sqlx::query_scalar(
        "select to_char(starts_at, 'DD/MM HH24:MI') || ' ' ||
                to_char((starts_at at time zone 'UTC') at time zone 'Europe/Rome', 'HH24:MI')
         from occurrence where offer_id = $1::uuid order by starts_at",
    )
    .bind(&offer)
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    assert_eq!(
        local,
        [
            "20/03 17:00 18:00",
            "27/03 17:00 18:00",
            "03/04 16:00 18:00"
        ]
    );
}

/// (c) Un `created_at` scritto dal database (`now()`) e un `deleted_at` scritto da Laravel sono
/// nello stesso fuso: si confrontano fra loro e con l'ora di Rust.
#[laravel::test]
async fn now_del_database_e_ora_di_laravel_nello_stesso_fuso(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let before = Utc::now();
    let p = person(&ctx, &c, "Bea", "1990-01-01").await;
    let card = ok(call(&ctx, &c, "GET", &format!("/api/persons/{p}"), None).await);
    let created = utc(card["created_at"].as_str().unwrap());
    let after = Utc::now();
    assert!(
        created >= before - chrono::Duration::seconds(5) && created <= after,
        "created_at {created} fuori da [{before}, {after}]"
    );
    ok(call(&ctx, &c, "DELETE", &format!("/api/persons/{p}"), None).await);
    let tenant = ctx.tenant(&ctx.a).await;
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    let (gap, past): (f64, bool) = sqlx::query_as(
        "select extract(epoch from deleted_at - created_at)::float8, deleted_at <= now()
         from person where id = $1::uuid",
    )
    .bind(&p)
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert!((0.0..60.0).contains(&gap), "scarto di {gap} secondi");
    assert!(past, "deleted_at nel futuro rispetto a now()");
}

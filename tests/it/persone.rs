//! Elenco delle persone: solo quelle dell'ente, ricerca, ordinamento, pagine, permesso.

use crate::common::{Ctx, login, send, setup};
use app::tenancy::begin;
use axum::http::StatusCode;
use serde_json::Value;
use uuid::Uuid;

async fn add_people(ctx: &Ctx, slug: &str, people: &[(&str, &str, Option<&str>)]) {
    let tenant: Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(slug)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = begin(&ctx.pool, tenant).await.unwrap();
    for (first, last, tax_code) in people {
        sqlx::query("insert into person (first_name, last_name, tax_code) values ($1, $2, $3)")
            .bind(first)
            .bind(last)
            .bind(tax_code)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
}

fn names(body: &Value) -> Vec<String> {
    body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            format!(
                "{} {}",
                p["last_name"].as_str().unwrap(),
                p["first_name"].as_str().unwrap()
            )
        })
        .collect()
}

#[laravel::test]
async fn elenco_ricerca_ordine_e_pagine(app: laravel::Application) {
    let ctx = setup(&app).await;
    add_people(
        &ctx,
        &ctx.a,
        &[
            ("Anna", "Rossi", Some("RSSNNA80A41F205X")),
            ("Luca", "Rossi", None),
            ("Giulia", "Ferrari", None),
        ],
    )
    .await;
    add_people(&ctx, &ctx.b, &[("Bruno", "Rossi", None)]).await;
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let get = |path: &'static str| send(&ctx.app, "GET", &ctx.a, path, Some(&cookie), None);

    let all = get("/api/persons").await;
    assert_eq!(all.status, StatusCode::OK);
    // l'account di seed è la persona "Admin <slug>"; Bruno sta nell'altro ente
    assert_eq!(all.body["total"], 4);
    assert_eq!(names(&all.body)[0], "Ferrari Giulia");

    let found = get("/api/persons?q=rossi%20an").await;
    assert_eq!(names(&found.body), ["Rossi Anna"]);
    let by_tax_code = get("/api/persons?q=rssnna").await;
    assert_eq!(by_tax_code.body["total"], 1);
    // i caratteri jolly dell'utente non valgono come jolly
    assert_eq!(get("/api/persons?q=%25").await.body["total"], 0);

    let desc = get("/api/persons?q=rossi&sort=-first_name").await;
    assert_eq!(names(&desc.body), ["Rossi Luca", "Rossi Anna"]);
    let page2 = get("/api/persons?q=rossi&per_page=1&page=2").await;
    assert_eq!(
        (
            names(&page2.body),
            page2.body["total"].as_i64(),
            page2.body["per_page"].as_i64()
        ),
        (vec!["Rossi Luca".to_owned()], Some(2), Some(1))
    );
    // un ordinamento sconosciuto ricade su quello predefinito, senza errori
    assert_eq!(
        get("/api/persons?sort=password_hash").await.status,
        StatusCode::OK
    );
}

#[laravel::test]
async fn senza_permesso_nessun_elenco(app: laravel::Application) {
    let ctx = setup(&app).await;
    let tenant: Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = begin(&ctx.pool, tenant).await.unwrap();
    sqlx::query("delete from role_assignment")
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let res = send(&ctx.app, "GET", &ctx.a, "/api/persons", Some(&cookie), None).await;
    assert_eq!(
        (res.status, res.body["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("auth.forbidden"))
    );
}

async fn call(
    ctx: &Ctx,
    cookie: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, method, &ctx.a, path, Some(cookie), body).await
}

#[laravel::test]
async fn scheda_creazione_e_modifica(app: laravel::Application) {
    let ctx = setup(&app).await;
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();

    // data di nascita e sesso si leggono dal codice fiscale; telefono e paese normalizzati
    let created = call(
        &ctx,
        &cookie,
        "POST",
        "/api/persons",
        Some(serde_json::json!({
            "first_name": " Laura ", "last_name": "Bianchi", "tax_code": "bnclra12p45l781r",
            "phone": "333 123 4567", "email": "laura@esempio.it", "country": "it"
        })),
    )
    .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.body);
    let p = &created.body;
    assert_eq!(
        (
            p["first_name"].as_str(),
            p["tax_code"].as_str(),
            p["birth_date"].as_str(),
            p["sex"].as_str()
        ),
        (
            Some("Laura"),
            Some("BNCLRA12P45L781R"),
            Some("2012-09-05"),
            Some("F")
        )
    );
    assert_eq!(
        (p["phone"].as_str(), p["country"].as_str()),
        (Some("+393331234567"), Some("IT"))
    );
    let id = p["id"].as_str().unwrap().to_owned();

    let fetched = call(&ctx, &cookie, "GET", &format!("/api/persons/{id}"), None).await;
    assert_eq!(fetched.body["last_name"], "Bianchi");

    let err = |body: Value| {
        let (ctx, cookie) = (&ctx, &cookie);
        async move {
            call(ctx, cookie, "POST", "/api/persons", Some(body))
                .await
                .body["error"]["code"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        }
    };
    use serde_json::json;
    assert_eq!(
        err(json!({"first_name": "", "last_name": "X"})).await,
        "person.name_required"
    );
    assert_eq!(
        err(json!({"first_name": "A", "last_name": "B", "tax_code": "BNCLRA12P45L781X"})).await,
        "person.tax_code_invalid"
    );
    assert_eq!(
        err(
            json!({"first_name": "A", "last_name": "B", "tax_code": "BNCLRA12P45L781R", "sex": "M"})
        )
        .await,
        "person.tax_code_mismatch"
    );
    assert_eq!(
        err(json!({"first_name": "A", "last_name": "B", "tax_code": "BNCLRA12P45L781R"})).await,
        "person.tax_code_taken"
    );
    assert_eq!(
        err(json!({"first_name": "A", "last_name": "B", "phone": "12"})).await,
        "person.phone_invalid"
    );

    // persona straniera senza codice fiscale
    let foreign = call(
        &ctx,
        &cookie,
        "POST",
        "/api/persons",
        Some(
            json!({"first_name": "Jean", "last_name": "Dupont", "birth_date": "1990-02-03",
                    "citizenship": "FR", "country": "FR", "phone": "+33 6 12 34 56 78"}),
        ),
    )
    .await;
    assert_eq!(foreign.status, StatusCode::CREATED, "{}", foreign.body);

    let updated = call(&ctx, &cookie, "PUT", &format!("/api/persons/{id}"),
        Some(json!({"first_name": "Laura", "last_name": "Bianchi Neri", "tax_code": "BNCLRA12P45L781R",
                    "city": "Verona", "province": "vr"})),
    )
    .await;
    assert_eq!(updated.status, StatusCode::OK, "{}", updated.body);
    assert_eq!(
        (
            updated.body["last_name"].as_str(),
            updated.body["province"].as_str(),
            updated.body["email"].as_str()
        ),
        (Some("Bianchi Neri"), Some("VR"), None),
        "la modifica sostituisce tutti i campi"
    );

    // un altro ente non vede né modifica la scheda
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let other = send(
        &ctx.app,
        "GET",
        &ctx.b,
        &format!("/api/persons/{id}"),
        Some(&bruno),
        None,
    )
    .await;
    assert_eq!(other.status, StatusCode::NOT_FOUND);
    let other = send(
        &ctx.app,
        "PUT",
        &ctx.b,
        &format!("/api/persons/{id}"),
        Some(&bruno),
        Some(json!({"first_name": "X", "last_name": "Y"})),
    )
    .await;
    assert_eq!(other.status, StatusCode::NOT_FOUND);

    // audit ed evento della modifica
    let tenant: Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = begin(&ctx.pool, tenant).await.unwrap();
    let (audits, events): (i64, i64) = sqlx::query_as(
        "select (select count(*) from audit_log where entity_id = $1),
                (select count(*) from domain_event where subject_id = $1)",
    )
    .bind(Uuid::parse_str(&id).unwrap())
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    assert_eq!((audits, events), (2, 2));
}

#[laravel::test]
async fn calcolo_del_codice_fiscale(app: laravel::Application) {
    let ctx = setup(&app).await;
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let post = |body: Value| {
        send(
            &ctx.app,
            "POST",
            &ctx.a,
            "/api/tax-code",
            Some(&cookie),
            Some(body),
        )
    };
    let res = post(serde_json::json!({"first_name": "Laura", "last_name": "Bianchi", "birth_date": "2012-09-05",
                                      "sex": "F", "birth_place": "verona"})).await;
    assert_eq!(res.body["tax_code"], "BNCLRA12P45L781R");
    let res = post(
        serde_json::json!({"first_name": "Jean", "last_name": "Dupont", "birth_date": "1990-02-03",
                                      "sex": "M", "birth_country": "FR"}),
    )
    .await;
    assert_eq!(
        res.body["tax_code"].as_str().map(|c| &c[11..15]),
        Some("Z110")
    );
    let res = post(
        serde_json::json!({"first_name": "A", "last_name": "B", "birth_date": "1990-02-03",
                                      "sex": "M", "birth_place": "Castro"}),
    )
    .await;
    assert_eq!(
        res.body["error"]["code"], "tax_code.place_unknown",
        "due comuni Castro: serve la sigla"
    );
    let places = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/places?q=castro",
        Some(&cookie),
        None,
    )
    .await;
    assert!(
        places
            .body
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p == "Castro (LE)")
    );
}

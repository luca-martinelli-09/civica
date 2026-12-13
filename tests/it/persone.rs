//! Persone: elenco con ricerca, ordinamento e pagine, scheda, creazione e modifica, permessi e
//! isolamento fra enti.

use app::models::Person;
use app::tenancy;
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use uuid::Uuid;

use crate::common::{Ctx, host, session, setup};

async fn people(app: &Application, ctx: &Ctx, sid: &str, query: &str) -> Vec<String> {
    app.get(format!("/api/persons{query}"))
        .header("host", host(&ctx.a))
        .cookie("sid", sid)
        .await
        .assert_ok()
        .json()["items"]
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
async fn elenco_ricerca_ordine_e_pagine(app: Application) {
    let ctx = setup(&app).await;
    tenancy::run(ctx.tenant(&ctx.a).await, async || {
        create!(Person {
            first_name: "Anna",
            last_name: "Rossi",
            tax_code: "RSSNNA80A41F205X"
        })
        .await?;
        create!(Person::factory() { first_name: "Luca", last_name: "Rossi" }).await?;
        create!(Person::factory() { first_name: "Giulia", last_name: "Ferrari" }).await?;
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
    tenancy::run(ctx.tenant(&ctx.b).await, async || {
        create!(Person::factory() { first_name: "Bruno", last_name: "Rossi" }).await
    })
    .await
    .unwrap();
    let sid = session(&app, &ctx.a, "anna@example.org", "password-di-a").await;
    let list = |path: &str| {
        app.get(path)
            .header("host", host(&ctx.a))
            .cookie("sid", &sid)
    };

    // l'account di seed è la persona "Admin <slug>"; Bruno sta nell'altro ente
    list("/api/persons")
        .await
        .assert_ok()
        .assert_json_path("total", 4)
        .assert_json_path("items.0.last_name", "Ferrari");
    assert_eq!(
        people(&app, &ctx, &sid, "?q=rossi%20an").await,
        ["Rossi Anna"]
    );
    list("/api/persons?q=rssnna")
        .await
        .assert_json_path("total", 1);
    // i caratteri jolly dell'utente non valgono come jolly
    list("/api/persons?q=%25")
        .await
        .assert_json_path("total", 0);

    assert_eq!(
        people(&app, &ctx, &sid, "?q=rossi&sort=-first_name").await,
        ["Rossi Luca", "Rossi Anna"]
    );
    list("/api/persons?q=rossi&per_page=1&page=2")
        .await
        .assert_json(json!({ "items": [{ "first_name": "Luca" }], "total": 2, "per_page": 1 }))
        .assert_json_count_at("items", 1);
    // un ordinamento fuori elenco è un 400, come gli altri valori illeggibili della query
    list("/api/persons?sort=password_hash")
        .await
        .assert_status(400);
}

#[laravel::test]
async fn senza_permesso_nessun_elenco(app: Application) {
    let ctx = setup(&app).await;
    tenancy::run(ctx.tenant(&ctx.a).await, async || {
        db::query!("delete from role_assignment").delete().await
    })
    .await
    .unwrap();
    let sid = session(&app, &ctx.a, "anna@example.org", "password-di-a").await;

    app.get("/api/persons")
        .header("host", host(&ctx.a))
        .cookie("sid", &sid)
        .await
        .assert_forbidden()
        .assert_json_path("error.code", "auth.forbidden");
}

#[laravel::test]
async fn scheda_creazione_e_modifica(app: Application) {
    let ctx = setup(&app).await;
    let sid = session(&app, &ctx.a, "anna@example.org", "password-di-a").await;
    let post = |body: serde_json::Value| {
        app.post("/api/persons")
            .header("host", host(&ctx.a))
            .cookie("sid", &sid)
            .json(body)
    };

    // data di nascita e sesso si leggono dal codice fiscale; telefono e paese normalizzati
    let created = post(json!({
        "first_name": " Laura ", "last_name": "Bianchi", "tax_code": "bnclra12p45l781r",
        "phone": "333 123 4567", "email": "laura@esempio.it", "country": "it"
    }))
    .await;
    created.assert_created().assert_json(json!({
        "first_name": "Laura", "tax_code": "BNCLRA12P45L781R", "birth_date": "2012-09-05",
        "sex": "F", "phone": "+393331234567", "country": "IT"
    }));
    let id: Uuid = created.json()["id"].as_str().unwrap().parse().unwrap();
    let card = format!("/api/persons/{id}");

    app.get(&card)
        .header("host", host(&ctx.a))
        .cookie("sid", &sid)
        .await
        .assert_ok()
        .assert_json_path("last_name", "Bianchi");

    for (body, code) in [
        (
            json!({"first_name": "", "last_name": "X"}),
            "person.name_required",
        ),
        (
            json!({"first_name": "A", "last_name": "B", "tax_code": "BNCLRA12P45L781X"}),
            "person.tax_code_invalid",
        ),
        (
            json!({"first_name": "A", "last_name": "B", "tax_code": "BNCLRA12P45L781R", "sex": "M"}),
            "person.tax_code_mismatch",
        ),
        (
            json!({"first_name": "A", "last_name": "B", "phone": "12"}),
            "person.phone_invalid",
        ),
    ] {
        post(body)
            .await
            .assert_bad_request()
            .assert_json_path("error.code", code);
    }
    post(json!({"first_name": "A", "last_name": "B", "tax_code": "BNCLRA12P45L781R"}))
        .await
        .assert_conflict()
        .assert_json_path("error.code", "person.tax_code_taken")
        // il web lo mostra sotto il campo
        .assert_json_path("error.fields.tax_code", "person.tax_code_taken");

    // persona straniera senza codice fiscale
    post(
        json!({"first_name": "Jean", "last_name": "Dupont", "birth_date": "1990-02-03",
                "citizenship": "FR", "country": "FR", "phone": "+33 6 12 34 56 78"}),
    )
    .await
    .assert_created();

    // la modifica sostituisce tutti i campi
    app.put(&card)
        .header("host", host(&ctx.a))
        .cookie("sid", &sid)
        .json(json!({"first_name": "Laura", "last_name": "Bianchi Neri", "tax_code": "BNCLRA12P45L781R",
                     "city": "Verona", "province": "vr"}))
        .await
        .assert_ok()
        .assert_json(json!({ "last_name": "Bianchi Neri", "province": "VR", "email": null }));

    // un altro ente non vede né modifica la scheda
    let bruno = session(&app, &ctx.b, "bruno@example.org", "password-di-b").await;
    app.get(&card)
        .header("host", host(&ctx.b))
        .cookie("sid", &bruno)
        .await
        .assert_not_found();
    app.put(&card)
        .header("host", host(&ctx.b))
        .cookie("sid", &bruno)
        .json(json!({"first_name": "X", "last_name": "Y"}))
        .await
        .assert_not_found();

    // audit ed evento della creazione e della modifica
    let (audits, events) = tenancy::run(ctx.tenant(&ctx.a).await, async || {
        let audits = db::table("audit_log")
            .filter(db::col("entity_id").eq(id))
            .count()
            .await?;
        let events = db::table("domain_event")
            .filter(db::col("subject_id").eq(id))
            .count()
            .await?;
        Ok::<_, laravel::Error>((audits, events))
    })
    .await
    .unwrap();
    assert_eq!((audits, events), (2, 2));
}

#[laravel::test]
async fn calcolo_del_codice_fiscale(app: Application) {
    let ctx = setup(&app).await;
    let sid = session(&app, &ctx.a, "anna@example.org", "password-di-a").await;
    let post = |body: serde_json::Value| {
        app.post("/api/tax-code")
            .header("host", host(&ctx.a))
            .cookie("sid", &sid)
            .json(body)
    };

    post(
        json!({"first_name": "Laura", "last_name": "Bianchi", "birth_date": "2012-09-05",
                "sex": "F", "birth_place": "verona"}),
    )
    .await
    .assert_json_path("tax_code", "BNCLRA12P45L781R");
    post(
        json!({"first_name": "Jean", "last_name": "Dupont", "birth_date": "1990-02-03",
                "sex": "M", "birth_country": "FR"}),
    )
    .await
    .assert_json_path_where("tax_code", |code: String| &code[11..15] == "Z110");
    // due comuni Castro: serve la sigla
    post(
        json!({"first_name": "A", "last_name": "B", "birth_date": "1990-02-03",
                "sex": "M", "birth_place": "Castro"}),
    )
    .await
    .assert_json_path("error.code", "tax_code.place_unknown");
    let places = app
        .get("/api/places?q=castro")
        .header("host", host(&ctx.a))
        .cookie("sid", &sid)
        .await
        .json();
    assert!(
        places
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p == "Castro (LE)")
    );
}

#[laravel::test]
async fn foto_della_persona(app: Application) {
    use crate::common::{login, send};
    use crate::progetti::{PNG, account, image_call, media_rows};
    use axum::http::StatusCode;
    use serde_json::json;
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let t = ctx.tenant(&ctx.a).await;
    let get = |path: String| {
        let (ctx, c) = (&ctx, c.clone());
        async move { send(&ctx.app, "GET", &ctx.a, &path, Some(&c), None).await }
    };
    let p = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/persons",
        Some(&c),
        Some(json!({"first_name": "Gea", "last_name": "Neri"})),
    )
    .await;
    let p = p.body["id"].as_str().unwrap().to_owned();
    let path = format!("/api/persons/{p}/photo");
    assert!(get(format!("/api/persons/{p}")).await.body["photo_url"].is_null());
    assert_eq!(
        image_call(&ctx, &c, "GET", &path, b"").await.0,
        StatusCode::NOT_FOUND
    );
    let (st, _, _) = image_call(&ctx, &c, "PUT", &path, b"<svg></svg>").await;
    assert_eq!((st, media_rows(t, &p).await), (StatusCode::BAD_REQUEST, 0));
    assert_eq!(
        image_call(&ctx, &c, "PUT", &path, PNG).await.0,
        StatusCode::NO_CONTENT
    );
    let first = get(format!("/api/persons/{p}")).await.body["photo_url"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(first.starts_with(&format!("{path}?v=")), "{first}");
    let list = get("/api/persons".into()).await.body;
    let row = list["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == p.as_str())
        .unwrap();
    assert_eq!(row["photo_url"], first.as_str());
    // ricerca globale ed elenco dei doppioni portano lo stesso indirizzo
    let found = get("/api/search?q=gea%20neri".into()).await.body;
    assert_eq!(found[0]["photo_url"], first.as_str(), "{found}");
    send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/persons",
        Some(&c),
        Some(json!({"first_name": "Gea", "last_name": "Neri"})),
    )
    .await;
    let dups = get("/api/persons/duplicates".into()).await.body;
    let urls: Vec<&serde_json::Value> = dups
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|d| [&d["a"], &d["b"]])
        .filter(|r| r["id"] == p.as_str())
        .map(|r| &r["photo_url"])
        .collect();
    assert_eq!(urls, [first.as_str()], "{dups}");
    let (st, cache, body) = image_call(&ctx, &c, "GET", &path, b"").await;
    assert_eq!((st, body.as_slice()), (StatusCode::OK, PNG));
    assert_eq!(
        cache.as_deref(),
        Some("private, max-age=31536000, immutable")
    );
    image_call(&ctx, &c, "PUT", &path, PNG).await;
    assert_ne!(
        get(format!("/api/persons/{p}")).await.body["photo_url"],
        first.as_str()
    );
    assert_eq!(media_rows(t, &p).await, 1);

    // chi legge soltanto vede, non cambia
    let (_, lia) = account(&ctx, &c, "Lia", &["person.read"]).await;
    assert_eq!(
        image_call(&ctx, &lia, "GET", &path, b"").await.0,
        StatusCode::OK
    );
    for m in ["PUT", "DELETE"] {
        assert_eq!(
            image_call(&ctx, &lia, m, &path, PNG).await.0,
            StatusCode::FORBIDDEN,
            "{m}"
        );
    }

    assert_eq!(
        image_call(&ctx, &c, "DELETE", &path, b"").await.0,
        StatusCode::NO_CONTENT
    );
    assert!(get(format!("/api/persons/{p}")).await.body["photo_url"].is_null());
    assert_eq!(media_rows(t, &p).await, 0);

    // una persona dell'altro ente non esiste
    let other = tenancy::run(ctx.tenant(&ctx.b).await, async || {
        create!(Person::factory() { first_name: "Bruno" }).await
    })
    .await
    .unwrap()
    .id;
    let other = format!("/api/persons/{other}/photo");
    for m in ["GET", "PUT", "DELETE"] {
        assert_eq!(
            image_call(&ctx, &c, m, &other, PNG).await.0,
            StatusCode::NOT_FOUND,
            "{m}"
        );
    }
}

#[laravel::test]
async fn riepilogo_della_scheda(app: Application) {
    use crate::common::{login, send};
    use crate::progetti::account;
    use app::sql::{self, Fetch as _};
    use axum::http::StatusCode;
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    // Mario: socio, con un tutore, un addebito annullato e uno aperto con una rata scaduta
    let mario = tenancy::run(ctx.tenant(&ctx.a).await, async || {
        let mario = create!(Person::factory() { first_name: "Mario" }).await?.id;
        let lucia = create!(Person::factory() { first_name: "Lucia" }).await?.id;
        let le: Uuid = sql::query(
            "insert into legal_entity (name, tax_code, code, legal_form)
             values ('Banda', '00000000000', 'banda', 'aps') returning id",
        )
        .scalar_one()
        .await?;
        sql::query(
            "insert into membership (legal_entity_id, member_number, category, admitted_on, person_id)
             values ($1, 7, 'ordinario', '2026-01-10', $2)",
        )
        .bind(le)
        .bind(mario)
        .exec()
        .await?;
        sql::query("insert into guardianship (guardian_id, ward_id) values ($1, $2)")
            .bind(lucia)
            .bind(mario)
            .exec()
            .await?;
        sql::query(
            "insert into charge (legal_entity_id, description, list_amount_cents, person_id, cancelled_at)
             values ($1, 'Annullato', 500, $2, now() at time zone 'utc')",
        )
        .bind(le)
        .bind(mario)
        .exec()
        .await?;
        let charge: Uuid = sql::query(
            "insert into charge (legal_entity_id, description, list_amount_cents, person_id)
             values ($1, 'Retta', 3000, $2) returning id",
        )
        .bind(le)
        .bind(mario)
        .scalar_one()
        .await?;
        sql::query(
            "insert into installment (charge_id, seq, due_date, amount_cents)
             values ($1, 1, (now() at time zone 'Europe/Rome')::date - 1, 1000),
                    ($1, 2, (now() at time zone 'Europe/Rome')::date + 30, 2000)",
        )
        .bind(charge)
        .exec()
        .await?;
        Ok::<_, laravel::Error>(mario)
    })
    .await
    .unwrap();
    let summary = |sid: String, id: Uuid| {
        let ctx = &ctx;
        async move {
            let path = format!("/api/persons/{id}/summary");
            send(&ctx.app, "GET", &ctx.a, &path, Some(&sid), None).await
        }
    };

    let s = summary(c.clone(), mario).await;
    assert_eq!(s.status, StatusCode::OK, "{}", s.body);
    let s = s.body;
    assert_eq!(s["membership"]["member_number"], 7, "{s}");
    assert_eq!(s["charges"], 2);
    assert_eq!(s["open_cents"], 3000);
    assert_eq!(s["overdue_cents"], 1000);
    assert_eq!(s["family"], 1);
    assert_eq!(s["bookings"], 0);
    assert_eq!(s["passes"], 0);
    assert_eq!(
        (s["cards"].clone(), s["documents"].clone()),
        (0.into(), 0.into())
    );

    // chi legge le persone senza la segreteria non vede prenotazioni né titoli d'ingresso altrui
    let (_, lia) = account(&ctx, &c, "Lia", &["person.read"]).await;
    let s = summary(lia, mario).await.body;
    assert!(s["bookings"].is_null() && s["passes"].is_null(), "{s}");
    assert!(s["next_booking_at"].is_null());
    assert_eq!(s["charges"], 2);
    // senza `person.read` nessun riepilogo
    let (_, teo) = account(&ctx, &c, "Teo", &["project.read"]).await;
    assert_eq!(summary(teo, mario).await.status, StatusCode::FORBIDDEN);

    // una persona dell'altro ente non esiste
    let other = tenancy::run(ctx.tenant(&ctx.b).await, async || {
        create!(Person::factory() { first_name: "Bruno" }).await
    })
    .await
    .unwrap()
    .id;
    assert_eq!(summary(c, other).await.status, StatusCode::NOT_FOUND);
}

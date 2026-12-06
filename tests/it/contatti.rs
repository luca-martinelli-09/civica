//! Contatti: schema dei punti di contatto, delle relazioni fra organizzazioni e dello storico.

use crate::common::setup;
use app::tenancy::begin;
use uuid::Uuid;

#[laravel::test]
async fn schema_dei_contatti_isolato(app: laravel::Application) {
    let ctx = setup(&app).await;
    let tenant = |slug: String| {
        let owner = ctx.owner.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>("select id from platform.tenant where slug = $1")
                .bind(slug)
                .fetch_one(&owner)
                .await
                .unwrap()
        }
    };
    let (a, b) = (tenant(ctx.a.clone()).await, tenant(ctx.b.clone()).await);

    let mut tx = begin(&ctx.pool, a).await.unwrap();
    let person: Uuid = sqlx::query_scalar(
        "insert into person (first_name, last_name) values ('Ada', 'Neri') returning id",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    sqlx::query("insert into contact_point (person_id, kind, value) values ($1, 'email', 'ada@example.org')")
        .bind(person)
        .execute(&mut *tx)
        .await
        .unwrap();
    let count: i64 = sqlx::query_scalar("select count(*) from contact_point")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(count, 1);
    tx.commit().await.unwrap();

    let mut tx = begin(&ctx.pool, b).await.unwrap();
    let count: i64 = sqlx::query_scalar("select count(*) from contact_point")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(count, 0);
    tx.rollback().await.unwrap();

    let mut tx = begin(&ctx.pool, a).await.unwrap();
    let senza_titolare =
        sqlx::query("insert into contact_point (kind, value) values ('email', 'x@example.org')")
            .execute(&mut *tx)
            .await;
    assert!(senza_titolare.is_err(), "un contatto senza titolare passa");
}

async fn call(
    ctx: &crate::common::Ctx,
    c: &str,
    method: &str,
    path: &str,
    body: Option<serde_json::Value>,
) -> crate::common::Resp {
    crate::common::send(&ctx.app, method, &ctx.a, path, Some(c), body).await
}

#[laravel::test]
async fn punti_di_contatto(app: laravel::Application) {
    use serde_json::json;
    let ctx = setup(&app).await;
    let c = crate::common::login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let persona = call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Riva"})),
    )
    .await;
    let persona = persona.body["id"].as_str().unwrap().to_owned();
    let ente = call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Comune di Sona"})),
    )
    .await;
    let ente = ente.body["id"].as_str().unwrap().to_owned();

    for (owner, key, path) in [
        (
            &persona,
            "person_id",
            format!("/api/persons/{persona}/contact-points"),
        ),
        (
            &ente,
            "organization_id",
            format!("/api/organizations/{ente}/contact-points"),
        ),
    ] {
        let add = |kind: &str, value: &str| {
            let mut b = json!({"kind": kind, "value": value, "label": "ufficio"});
            b[key] = json!(owner);
            call(&ctx, &c, "POST", "/api/contact-points", Some(b))
        };
        assert_eq!(add("phone", "045 1234567").await.status, 201);
        assert_eq!(add("email", "Mario@Example.org").await.status, 201);
        let bad = add("email", "x").await;
        assert_eq!(
            (bad.status.as_u16(), bad.body["error"]["code"].as_str()),
            (400, Some("contact.email_invalid"))
        );
        let list = call(&ctx, &c, "GET", &path, None).await;
        let values: Vec<_> = list
            .body
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["value"].as_str().unwrap())
            .collect();
        assert_eq!(
            values,
            ["mario@example.org", "+390451234567"],
            "{}",
            list.body
        );
    }
    let senza = call(
        &ctx,
        &c,
        "POST",
        "/api/contact-points",
        Some(json!({"kind": "email", "value": "a@example.org"})),
    )
    .await;
    assert_eq!(senza.body["error"]["code"], "contact.owner_invalid");
    let doppio = call(&ctx, &c, "POST", "/api/contact-points", Some(json!({"kind": "email", "value": "a@example.org", "person_id": persona, "organization_id": ente}))).await;
    assert_eq!(doppio.body["error"]["code"], "contact.owner_invalid");
    let tipo = call(
        &ctx,
        &c,
        "POST",
        "/api/contact-points",
        Some(json!({"kind": "fax", "value": "1", "person_id": persona})),
    )
    .await;
    assert_eq!(tipo.body["error"]["code"], "contact.kind_invalid");

    // modifica e rimozione
    let list = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{persona}/contact-points"),
        None,
    )
    .await;
    let id = list.body[0]["id"].as_str().unwrap().to_owned();
    let put = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/contact-points/{id}"),
        Some(json!({"kind": "website", "value": "example.org"})),
    )
    .await;
    assert_eq!(put.status, 204);
    let list = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{persona}/contact-points"),
        None,
    )
    .await;
    assert!(
        list.body
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["value"] == "https://example.org")
    );
    assert_eq!(
        call(
            &ctx,
            &c,
            "DELETE",
            &format!("/api/contact-points/{id}"),
            None
        )
        .await
        .status,
        204
    );

    // solo `person.read`: legge, non scrive
    let role = call(&ctx, &c, "POST", "/api/roles", Some(json!({"key": "lettore", "name": "Lettore", "reach": "all", "permissions": ["person.read"]}))).await;
    let role = role.body["id"].as_str().unwrap().to_owned();
    let carla = call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Carla", "last_name": "Neri", "email": "carla@example.org"})),
    )
    .await;
    let carla = carla.body["id"].as_str().unwrap().to_owned();
    let inv = call(
        &ctx,
        &c,
        "POST",
        "/api/accounts/invitations",
        Some(json!({"person_id": carla})),
    )
    .await;
    let account = inv.body["account_id"].as_str().unwrap().to_owned();
    let tenant: Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = begin(&ctx.pool, tenant).await.unwrap();
    sqlx::query("update account set password_hash = $2, status = 'active' where id = $1")
        .bind(Uuid::parse_str(&account).unwrap())
        .bind(app::auth::hash_password("password-di-carla").await.unwrap())
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let a = call(
        &ctx,
        &c,
        "POST",
        "/api/role-assignments",
        Some(json!({"account_id": account, "role_id": role})),
    )
    .await;
    assert!(a.status.is_success(), "{}", a.body);
    let r = crate::common::login(&ctx.app, &ctx.a, "carla@example.org", "password-di-carla")
        .await
        .session_cookie
        .unwrap();
    let w = call(
        &ctx,
        &r,
        "POST",
        "/api/contact-points",
        Some(json!({"kind": "email", "value": "b@example.org", "person_id": persona})),
    )
    .await;
    assert_eq!(w.status, 403, "{}", w.body);
    let l = call(
        &ctx,
        &r,
        "GET",
        &format!("/api/persons/{persona}/contact-points"),
        None,
    )
    .await;
    assert_eq!(l.status, 200);
}

#[laravel::test]
async fn scheda_organizzazione(app: laravel::Application) {
    use serde_json::json;
    let ctx = setup(&app).await;
    let c = crate::common::login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let ente = call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Comune di Sona"})),
    )
    .await;
    let ente = ente.body["id"].as_str().unwrap().to_owned();
    let scheda = call(&ctx, &c, "GET", &format!("/api/organizations/{ente}"), None).await;
    assert_eq!(scheda.body["name"], "Comune di Sona");
}

#[laravel::test]
async fn storico_dei_contatti(app: laravel::Application) {
    use serde_json::json;
    let ctx = setup(&app).await;
    let c = crate::common::login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let bea = call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Bea", "last_name": "Riva"})),
    )
    .await;
    let bea = bea.body["id"].as_str().unwrap().to_owned();
    let comune = call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Comune di Sona"})),
    )
    .await;
    let comune = comune.body["id"].as_str().unwrap().to_owned();

    let canali = call(&ctx, &c, "GET", "/api/contact-channels", None).await;
    assert_eq!(canali.body.as_array().unwrap().len(), 7, "{}", canali.body);
    assert_eq!(canali.body[0]["code"], "phone");
    assert_eq!(canali.body[0]["label"], "Telefono");

    let nuovo = |channel: &str, persons: Vec<&str>, organizations: Vec<&str>| {
        json!({"channel": channel, "subject": "Patrocinio festa", "outcome": "Richiamare a gennaio",
               "persons": persons, "organizations": organizations})
    };
    let ok = call(
        &ctx,
        &c,
        "POST",
        "/api/contact-logs",
        Some(nuovo("phone", vec![&bea], vec![&comune])),
    )
    .await;
    assert_eq!(ok.status, 201, "{}", ok.body);
    let id = ok.body["id"].as_str().unwrap().to_owned();

    for filtro in [
        format!("person_id={bea}"),
        format!("organization_id={comune}"),
    ] {
        let l = call(
            &ctx,
            &c,
            "GET",
            &format!("/api/contact-logs?{filtro}"),
            None,
        )
        .await;
        assert_eq!(l.status, 200, "{}", l.body);
        let l = l.body.as_array().unwrap();
        assert_eq!(l.len(), 1, "{filtro}");
        assert_eq!(l[0]["subject"], "Patrocinio festa");
        assert_eq!(l[0]["channel_label"], "Telefono");
        assert_eq!(l[0]["by_name"], format!("Admin {}", ctx.a));
        assert_eq!(l[0]["parties"].as_array().unwrap().len(), 2, "{}", l[0]);
    }

    let nessuna = call(
        &ctx,
        &c,
        "POST",
        "/api/contact-logs",
        Some(nuovo("phone", vec![], vec![])),
    )
    .await;
    assert_eq!(nessuna.body["error"]["code"], "contact.parties_required");
    let fax = call(
        &ctx,
        &c,
        "POST",
        "/api/contact-logs",
        Some(nuovo("fax", vec![&bea], vec![])),
    )
    .await;
    assert_eq!(fax.body["error"]["code"], "contact.channel_invalid");
    let mut vuoto = nuovo("phone", vec![&bea], vec![]);
    vuoto["subject"] = json!("  ");
    let vuoto = call(&ctx, &c, "POST", "/api/contact-logs", Some(vuoto)).await;
    assert_eq!(vuoto.body["error"]["code"], "contact.subject_required");
    let filtri = call(&ctx, &c, "GET", "/api/contact-logs", None).await;
    assert_eq!(filtri.body["error"]["code"], "contact.filter_invalid");

    // modifica: le parti si sostituiscono; rimozione
    let put = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/contact-logs/{id}"),
        Some(nuovo("email", vec![&bea], vec![])),
    )
    .await;
    assert_eq!(put.status, 204, "{}", put.body);
    let l = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/contact-logs?person_id={bea}"),
        None,
    )
    .await;
    assert_eq!(l.body[0]["channel_label"], "Email");
    assert_eq!(l.body[0]["parties"].as_array().unwrap().len(), 1);
    let l = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/contact-logs?organization_id={comune}"),
        None,
    )
    .await;
    assert_eq!(l.body.as_array().unwrap().len(), 0);
    let del = call(&ctx, &c, "DELETE", &format!("/api/contact-logs/{id}"), None).await;
    assert_eq!(del.status, 204);
    let l = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/contact-logs?person_id={bea}"),
        None,
    )
    .await;
    assert_eq!(l.body.as_array().unwrap().len(), 0);
}

#[laravel::test]
async fn storico_dei_contatti_con_portata_limitata(app: laravel::Application) {
    use serde_json::json;
    let ctx = setup(&app).await;
    let a = crate::common::login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |r: crate::common::Resp| {
        assert!(r.status.is_success(), "{} {}", r.status, r.body);
        r.body["id"].as_str().unwrap().to_owned()
    };
    let persona = |first: &str| json!({"first_name": first, "last_name": "Prova", "email": format!("{}@example.org", first.to_lowercase())});

    // Carla: ruolo sulle sole persone che inserisce lei
    let carla = id(call(&ctx, &a, "POST", "/api/persons", Some(persona("Carla"))).await);
    let account = call(
        &ctx,
        &a,
        "POST",
        "/api/accounts/invitations",
        Some(json!({"person_id": carla})),
    )
    .await;
    let account = account.body["account_id"].as_str().unwrap().to_owned();
    let mut tx = begin(&ctx.pool, ctx.tenant(&ctx.a).await).await.unwrap();
    sqlx::query("update account set password_hash = $2, status = 'active' where id = $1")
        .bind(Uuid::parse_str(&account).unwrap())
        .bind(app::auth::hash_password("password-di-carla").await.unwrap())
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let role = id(call(
        &ctx,
        &a,
        "POST",
        "/api/roles",
        Some(json!({"key": "propri", "name": "Propri",
        "reach": "own", "permissions": ["person.read", "person.write"]})),
    )
    .await);
    id(call(
        &ctx,
        &a,
        "POST",
        "/api/role-assignments",
        Some(json!({"account_id": account, "role_id": role})),
    )
    .await);
    let c = crate::common::login(&ctx.app, &ctx.a, "carla@example.org", "password-di-carla")
        .await
        .session_cookie
        .unwrap();

    let dino = id(call(&ctx, &c, "POST", "/api/persons", Some(persona("Dino"))).await);
    let eva = id(call(&ctx, &a, "POST", "/api/persons", Some(persona("Eva"))).await);
    let log = |subject: &str, persons: Vec<&str>| json!({"channel": "phone", "subject": subject, "persons": persons, "organizations": []});
    // il contatto con sole persone alla sua portata lo scrive lei
    id(call(
        &ctx,
        &c,
        "POST",
        "/api/contact-logs",
        Some(log("Solo Dino", vec![&dino])),
    )
    .await);
    let misto = id(call(
        &ctx,
        &a,
        "POST",
        "/api/contact-logs",
        Some(log("Dino ed Eva", vec![&dino, &eva])),
    )
    .await);

    // Carla vede il contatto con sole persone alla sua portata, non quello che coinvolge Eva
    let l = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/contact-logs?person_id={dino}"),
        None,
    )
    .await;
    assert_eq!(l.status, 200, "{}", l.body);
    let l = l.body.as_array().unwrap();
    assert_eq!(l.len(), 1, "{l:?}");
    assert_eq!(l[0]["subject"], "Solo Dino");

    let put = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/contact-logs/{misto}"),
        Some(log("Riscritto", vec![&dino])),
    )
    .await;
    assert_eq!(put.status, 404, "{}", put.body);
    let del = call(
        &ctx,
        &c,
        "DELETE",
        &format!("/api/contact-logs/{misto}"),
        None,
    )
    .await;
    assert_eq!(del.status, 404, "{}", del.body);

    // per chi vede tutti il contatto resta intatto, con entrambe le parti
    let l = call(
        &ctx,
        &a,
        "GET",
        &format!("/api/contact-logs?person_id={eva}"),
        None,
    )
    .await;
    let l = l.body.as_array().unwrap();
    assert_eq!(l.len(), 1, "{l:?}");
    assert_eq!(l[0]["subject"], "Dino ed Eva");
    assert_eq!(l[0]["parties"].as_array().unwrap().len(), 2, "{}", l[0]);
}

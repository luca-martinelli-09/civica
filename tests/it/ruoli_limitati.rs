//! Ruoli limitati: la segreteria di una sezione vede solo le persone della sua sezione (e chi inserisce
//! lei), un ruolo su un gruppo aggiunge i membri del gruppo; un ruolo limitato non ha i permessi che
//! non riguardano le persone.

use crate::common::{Ctx, login, send, setup};
use app::tenancy::begin;
use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

async fn call(
    ctx: &Ctx,
    c: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, method, &ctx.a, path, Some(c), body).await
}

async fn id(res: crate::common::Resp) -> String {
    assert!(res.status.is_success(), "{} {}", res.status, res.body);
    res.body["id"].as_str().unwrap().to_owned()
}

#[laravel::test]
async fn segreteria_di_sezione_e_gruppo(app: laravel::Application) {
    let ctx = setup(&app).await;
    let a = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let post = |path: &'static str, body: Value| {
        let (ctx, a) = (&ctx, a.clone());
        async move { call(ctx, &a, "POST", path, Some(body)).await }
    };
    let entity = id(post(
        "/api/legal-entities",
        json!({"code": "pol", "name": "Polisportiva",
        "legal_form": "asd", "tax_code": "01234567897", "fiscal_year_start_month": 9}),
    )
    .await)
    .await;
    let unit = |code: &str| json!({"code": code, "name": code.to_uppercase(), "legal_entity_id": entity, "active": true});
    let calcio = id(post("/api/units", unit("calcio")).await).await;
    let tennis = id(post("/api/units", unit("tennis")).await).await;
    let kind = id(post(
        "/api/relationship-types",
        json!({"code": "atleta", "name": "Atleta", "active": true}),
    )
    .await)
    .await;
    let person = |first: &str| json!({"first_name": first, "last_name": "Prova"});
    let marco = id(post("/api/persons", person("Marco")).await).await;
    let lina = id(post("/api/persons", person("Lina")).await).await;
    let sara = id(post("/api/persons", person("Sara")).await).await;
    for (who, section) in [(&marco, &calcio), (&lina, &tennis)] {
        id(post(
            "/api/person-relationships",
            json!({"relationship_type_id": kind, "person_id": who,
            "section_id": section, "valid_from": "2026-09-01"}),
        )
        .await)
        .await;
    }

    let bad = post(
        "/api/roles",
        json!({"key": "sez", "name": "Sezione", "reach": "section",
        "permissions": ["person.read", "ledger.manage"]}),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "role.reach_permission");
    let role = id(post(
        "/api/roles",
        json!({"key": "segreteria-sezione", "name": "Segreteria di sezione",
        "reach": "section", "permissions": ["person.read", "person.write"]}),
    )
    .await)
    .await;

    let carla = id(post(
        "/api/persons",
        json!({"first_name": "Carla", "last_name": "Neri",
        "email": "carla@example.org"}),
    )
    .await)
    .await;
    let account = post("/api/accounts/invitations", json!({"person_id": carla})).await;
    let account = account.body["account_id"].as_str().unwrap().to_owned();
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

    let assign = |body: Value| post("/api/role-assignments", body);
    let missing = assign(json!({"account_id": account, "role_id": role})).await;
    assert_eq!(missing.body["error"]["code"], "role.scope_invalid");
    id(assign(json!({"account_id": account, "role_id": role, "section_id": calcio})).await).await;

    let c = login(&ctx.app, &ctx.a, "carla@example.org", "password-di-carla")
        .await
        .session_cookie
        .unwrap();
    let sees = |who: String| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            call(ctx, &c, "GET", &format!("/api/persons/{who}"), None)
                .await
                .status
                == StatusCode::OK
        }
    };
    assert!(sees(marco.clone()).await, "Marco è del calcio");
    assert!(sees(carla.clone()).await, "sé stessa");
    assert!(!sees(lina.clone()).await, "Lina è del tennis");
    assert!(!sees(sara.clone()).await, "Sara non è di nessuna sezione");
    let new = call(&ctx, &c, "POST", "/api/persons", Some(person("Nuovo"))).await;
    let new = id(new).await;
    assert!(sees(new).await, "chi inserisce lei resta visibile");

    // l'account (email, stato) di chi è fuori portata non si legge nemmeno dalla scheda accessi
    let tina = id(post(
        "/api/persons",
        json!({"first_name": "Tina", "last_name": "Fuori", "email": "tina@example.org"}),
    )
    .await)
    .await;
    post("/api/accounts/invitations", json!({"person_id": tina})).await;
    let access = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{tina}/access"),
        None,
    )
    .await;
    assert_eq!(access.body["account"], Value::Null, "{}", access.body);
    let mine = call(
        &ctx,
        &a,
        "GET",
        &format!("/api/persons/{tina}/access"),
        None,
    )
    .await;
    assert_eq!(mine.body["account"]["email"], "tina@example.org");

    // un secondo ruolo, sul gruppo del tennis dove c'è Lina
    let group = id(post(
        "/api/standing-groups",
        json!({"code": "agonisti", "name": "Agonisti",
        "section_id": tennis}),
    )
    .await)
    .await;
    let path = format!("/api/standing-groups/{group}/members");
    id(call(&ctx, &a, "POST", &path, Some(json!({"person_id": lina}))).await).await;
    let coro = id(post(
        "/api/roles",
        json!({"key": "gruppo", "name": "Responsabile di gruppo",
        "reach": "group", "permissions": ["person.read"]}),
    )
    .await)
    .await;
    id(assign(json!({"account_id": account, "role_id": coro, "standing_group_id": group})).await)
        .await;
    assert!(sees(lina).await, "Lina è nel gruppo");
    assert!(!sees(sara).await);

    let detail = call(&ctx, &a, "GET", &format!("/api/roles/{role}"), None).await;
    assert_eq!(detail.body["role"]["reach"], "section");
    assert_eq!(
        detail.body["holders"][0]["person_name"], "Neri Carla",
        "{}",
        detail.body
    );
    assert_eq!(detail.body["holders"][0]["scope_name"], "CALCIO");
}

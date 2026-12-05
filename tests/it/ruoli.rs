//! Ruoli personalizzati e deleghe a tempo: i permessi seguono le assegnazioni valide oggi, una
//! delega scaduta non dà più accesso, l'ultimo amministratore non si toglie.

use crate::common::{login, send, setup};
use app::tenancy::begin;
use axum::http::StatusCode;
use chrono::Duration;
use serde_json::{Value, json};
use uuid::Uuid;

#[laravel::test]
async fn ruoli_e_deleghe(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let c = Some(admin.as_str());
    let post = |path: &str, body: Value| {
        let path = path.to_owned();
        let (ctx, c) = (&ctx, c);
        async move { send(&ctx.app, "POST", &ctx.a, &path, c, Some(body)).await }
    };

    let bad = post(
        "/api/roles",
        json!({"key": "x", "name": "X", "permissions": ["person.fly"]}),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "role.permission_unknown");
    let bad = post(
        "/api/roles",
        json!({"key": "admin", "name": "X", "permissions": []}),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "structure.code_invalid");
    let role = post(
        "/api/roles",
        json!({"key": "segreteria", "name": "Segreteria", "permissions": ["person.read", "person.write"]}),
    )
    .await;
    assert_eq!(role.status, StatusCode::CREATED, "{}", role.body);
    let role = role.body["id"].as_str().unwrap().to_owned();

    // Carla, con un account, fa la segreteria per delega fino a ieri
    let carla = post(
        "/api/persons",
        json!({"first_name": "Carla", "last_name": "Neri", "email": "carla@example.org"}),
    )
    .await
    .body["id"]
        .as_str()
        .unwrap()
        .to_owned();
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

    let today = app::tenancy::today_offline();
    let expired = post(
        "/api/role-assignments",
        json!({"account_id": account, "role_id": role, "valid_from": today - Duration::days(10),
               "valid_to": today - Duration::days(1), "note": "Ferie del tesoriere"}),
    )
    .await;
    assert_eq!(expired.status, StatusCode::CREATED, "{}", expired.body);
    let carla_session = login(&ctx.app, &ctx.a, "carla@example.org", "password-di-carla")
        .await
        .session_cookie
        .unwrap();
    let list = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/persons",
        Some(&carla_session),
        None,
    )
    .await;
    assert_eq!(
        list.status,
        StatusCode::FORBIDDEN,
        "la delega scaduta non dà accesso"
    );

    let current = post(
        "/api/role-assignments",
        json!({"account_id": account, "role_id": role, "valid_to": today + Duration::days(7)}),
    )
    .await;
    let current = current.body["id"].as_str().unwrap().to_owned();
    let list = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/persons",
        Some(&carla_session),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::OK);
    // ma non gestisce i ruoli
    let roles = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/roles",
        Some(&carla_session),
        None,
    )
    .await;
    assert_eq!(roles.status, StatusCode::FORBIDDEN);

    let access = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!("/api/persons/{carla}/access"),
        c,
        None,
    )
    .await;
    let assignments = access.body["assignments"].as_array().unwrap();
    assert_eq!(assignments.len(), 2);
    assert_eq!(
        (
            assignments[0]["active"].as_bool(),
            assignments[1]["active"].as_bool()
        ),
        (Some(true), Some(false))
    );
    assert_eq!(assignments[1]["note"], "Ferie del tesoriere");

    // tolta oggi (cominciata oggi: sparisce), niente più accesso
    let res = post(&format!("/api/role-assignments/{current}/end"), json!(null)).await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let list = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/persons",
        Some(&carla_session),
        None,
    )
    .await;
    assert_eq!(list.status, StatusCode::FORBIDDEN);

    // l'ultimo amministratore resta
    let me = send(&ctx.app, "GET", &ctx.a, "/api/me", c, None).await;
    let anna = sqlx::query_scalar::<_, Uuid>("select person_id from account where id = $1");
    let mut tx = begin(&ctx.pool, tenant).await.unwrap();
    let anna = anna
        .bind(Uuid::parse_str(me.body["account_id"].as_str().unwrap()).unwrap())
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    drop(tx);
    let access = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!("/api/persons/{anna}/access"),
        c,
        None,
    )
    .await;
    let admin_assignment = access.body["assignments"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let res = post(
        &format!("/api/role-assignments/{admin_assignment}/end"),
        json!(null),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "role.last_admin");

    let roles = send(&ctx.app, "GET", &ctx.a, "/api/roles", c, None).await;
    let system = roles.body["roles"][0].clone();
    assert_eq!(system["is_system"], true);
    let res = send(
        &ctx.app,
        "PUT",
        &ctx.a,
        &format!("/api/roles/{}", system["id"].as_str().unwrap()),
        c,
        Some(json!({"key": "capo", "name": "Capo", "permissions": []})),
    )
    .await;
    assert_eq!(res.body["error"]["code"], "role.system");
}

#[laravel::test]
async fn permessi_dei_progetti(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let c = Some(admin.as_str());
    let roles = send(&ctx.app, "GET", &ctx.a, "/api/roles", c, None).await;
    let catalog = roles.body["permissions"].as_array().unwrap();
    for p in ["project.read", "project.manage"] {
        assert!(catalog.iter().any(|x| x == p), "{p}");
        let limited = roles.body["limited_permissions"].as_array().unwrap();
        assert!(!limited.iter().any(|x| x == p), "{p}");
    }
    let bad = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/roles",
        c,
        Some(json!({"key": "sez", "name": "Sezione", "reach": "section",
        "permissions": ["project.read"]})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "role.reach_permission");
}

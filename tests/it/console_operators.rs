//! Console: operatori invitati per email (link di 48 ore, una volta sola, poi la verifica in due
//! passaggi), modifiche, disattivazione, azzeramento della verifica ed eliminazione; nessuno
//! agisce su sé stesso.

use crate::common::{Ctx, setup};
use crate::console::console_call;
use crate::console_tenants::{PASSWORD, actions, operator};
use base64::Engine as _;
use serde_json::{Value, json};

/// Il token dell'ultimo invito accodato all'indirizzo (nel job dell'email della piattaforma).
async fn invite_token(ctx: &Ctx, email: &str) -> String {
    let payload: String = sqlx::query_scalar(
        "select payload::text from jobs where payload::text like '%' || $1 || '%' order by id desc limit 1",
    )
    .bind(email)
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    // nella coda il link è cifrato: si apre con la chiave della piattaforma
    assert!(!payload.contains("token="));
    let job: Value = serde_json::from_str(&payload).unwrap();
    let mail = &job["data"]["payload"];
    let sealed = base64::engine::general_purpose::STANDARD
        .decode(mail["sealed"].as_str().unwrap())
        .unwrap();
    let id = mail["id"].as_str().unwrap().parse().unwrap();
    let master = app::crypto::MasterKey::from_env().unwrap();
    let plain = app::crypto::decrypt_platform(&master, "platform_email", id, &sealed).unwrap();
    let payload = String::from_utf8(plain).unwrap();
    let after = payload.split("token=").nth(1).expect("link nell'email");
    after
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .collect()
}

async fn invite(ctx: &Ctx, psid: &str, email: &str) -> (u16, Value) {
    let (status, body, _) = console_call(
        ctx,
        "POST",
        "/api/platform/operators",
        Some(psid),
        Some(json!({"name": "Nina Nuova", "email": email})),
    )
    .await;
    (status, body)
}

async fn accept(ctx: &Ctx, token: &str, password: &str) -> (u16, Value, Option<String>) {
    console_call(
        ctx,
        "POST",
        "/api/platform/invitation/acceptance",
        None,
        Some(json!({"token": token, "password": password})),
    )
    .await
}

fn new_email() -> String {
    format!("nina-{}@piattaforma.example", uuid::Uuid::new_v4().simple())
}

#[laravel::test]
async fn invito_accettato_una_volta_poi_verifica(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (me, psid, _) = operator(&ctx).await;
    let email = new_email();
    let (status, body) = invite(&ctx, &psid, &email.to_uppercase()).await;
    assert_eq!(status, 201, "{body}");
    let id = body["id"].as_str().unwrap().to_owned();
    let (status, body) = invite(&ctx, &psid, &email).await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (409, &json!("console.email_taken"))
    );

    let (_, list, _) =
        console_call(&ctx, "GET", "/api/platform/operators", Some(&psid), None).await;
    let row = list
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == id.as_str())
        .unwrap();
    assert_eq!(row["status"], "invited");
    assert_eq!(row["email"], email.as_str(), "in minuscolo");
    assert_eq!(row["me"], false);

    // senza password non si entra
    let (status, _, _) = console_call(
        &ctx,
        "POST",
        "/api/platform/login",
        None,
        Some(json!({"email": email, "password": "qualunque-password"})),
    )
    .await;
    assert_eq!(status, 401);

    let token = invite_token(&ctx, &email).await;
    let (status, body, _) = accept(&ctx, &token, "corta").await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (400, &json!("auth.password_too_short"))
    );
    let (status, body, cookie) = accept(&ctx, &token, PASSWORD).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["stage"], "setup");
    let setup = cookie.unwrap();
    let (status, _, _) =
        console_call(&ctx, "GET", "/api/platform/2fa/setup", Some(&setup), None).await;
    assert_eq!(status, 200, "subito l'attivazione della verifica");
    let (status, _, _) =
        console_call(&ctx, "GET", "/api/platform/tenants", Some(&setup), None).await;
    assert_eq!(status, 403);

    // il link vale una volta
    let (status, body, _) = accept(&ctx, &token, PASSWORD).await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (400, &json!("auth.token_invalid"))
    );

    // scaduto non vale
    let late = new_email();
    assert_eq!(invite(&ctx, &psid, &late).await.0, 201);
    let token = invite_token(&ctx, &late).await;
    sqlx::query(
        "update platform.operator_invite set expires_at = now() - interval '1 minute'
         where operator_id = (select id from platform.operator where email = $1)",
    )
    .bind(&late)
    .execute(&ctx.owner)
    .await
    .unwrap();
    let (status, _, _) = accept(&ctx, &token, PASSWORD).await;
    assert_eq!(status, 400);
    // un nuovo invito sì
    let late_id: uuid::Uuid =
        sqlx::query_scalar("select id from platform.operator where email = $1")
            .bind(&late)
            .fetch_one(&ctx.owner)
            .await
            .unwrap();
    let (status, _, _) = console_call(
        &ctx,
        "POST",
        &format!("/api/platform/operators/{late_id}/invitation"),
        Some(&psid),
        None,
    )
    .await;
    assert_eq!(status, 204);
    let token = invite_token(&ctx, &late).await;
    assert_eq!(accept(&ctx, &token, PASSWORD).await.0, 200);

    assert_eq!(
        actions(&ctx, &me).await,
        ["operator.invite", "operator.invite", "operator.reinvite"]
    );
    let accepted: i64 = sqlx::query_scalar(
        "select count(*) from platform.operator_action a join platform.operator o on o.id = a.operator_id
         where o.email in ($1, $2) and a.action = 'operator.accept'",
    )
    .bind(&email)
    .bind(&late)
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    assert_eq!(accepted, 2);
}

#[laravel::test]
async fn regole_su_se_stessi_e_sugli_altri(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (me, psid, _) = operator(&ctx).await;
    let (other, other_psid, _) = operator(&ctx).await;
    let id = |email: String| {
        let ctx = &ctx;
        async move {
            sqlx::query_scalar::<_, uuid::Uuid>("select id from platform.operator where email = $1")
                .bind(email)
                .fetch_one(&ctx.owner)
                .await
                .unwrap()
        }
    };
    let (my_id, other_id) = (id(me.clone()).await, id(other.clone()).await);
    let call = |method: &'static str, path: String, body: Option<Value>| {
        let (ctx, psid) = (&ctx, psid.clone());
        async move { console_call(ctx, method, &path, Some(&psid), body).await }
    };
    let on = |who: uuid::Uuid, p: &str| format!("/api/platform/operators/{who}{p}");

    // su sé stessi no
    for (method, path, body) in [
        ("POST", on(my_id, "/status"), Some(json!({"active": false}))),
        ("DELETE", on(my_id, ""), None),
        ("POST", on(my_id, "/2fa-reset"), None),
    ] {
        let (status, body, _) = call(method, path.clone(), body).await;
        assert_eq!(
            (status, &body["error"]["code"]),
            (409, &json!("console.self")),
            "{path}"
        );
    }

    // disattivato: le sue sessioni si chiudono e non entra; riattivato sì
    assert_eq!(
        call(
            "POST",
            on(other_id, "/status"),
            Some(json!({"active": false}))
        )
        .await
        .0,
        204
    );
    let (status, _, _) =
        console_call(&ctx, "GET", "/api/platform/me", Some(&other_psid), None).await;
    assert_eq!(status, 401);
    let login = || {
        let (ctx, other) = (&ctx, other.clone());
        async move {
            console_call(
                ctx,
                "POST",
                "/api/platform/login",
                None,
                Some(json!({"email": other, "password": PASSWORD})),
            )
            .await
        }
    };
    assert_eq!(login().await.0, 401);
    assert_eq!(
        call(
            "POST",
            on(other_id, "/status"),
            Some(json!({"active": true}))
        )
        .await
        .0,
        204
    );
    assert_eq!(login().await.1["stage"], "challenge");

    // azzerata la verifica, al prossimo accesso la riattiva
    assert_eq!(call("POST", on(other_id, "/2fa-reset"), None).await.0, 204);
    assert_eq!(login().await.1["stage"], "setup");

    // nome ed email; non l'email di un altro
    let (status, body, _) = call(
        "PUT",
        on(other_id, ""),
        Some(json!({"name": "Olga Rinominata", "email": me})),
    )
    .await;
    assert_eq!(
        (status, &body["error"]["code"]),
        (409, &json!("console.email_taken"))
    );
    assert_eq!(body["error"]["fields"]["email"], "console.email_taken");
    let renamed = format!("x-{other}");
    let (status, _, _) = call(
        "PUT",
        on(other_id, ""),
        Some(json!({"name": "Olga Rinominata", "email": renamed})),
    )
    .await;
    assert_eq!(status, 204);

    // eliminato: non entra, non è nell'elenco, l'email torna libera
    assert_eq!(call("DELETE", on(other_id, ""), None).await.0, 204);
    let (_, list, _) = call("GET", "/api/platform/operators".into(), None).await;
    assert!(
        list.as_array()
            .unwrap()
            .iter()
            .all(|o| o["id"] != other_id.to_string())
    );
    let (status, _, _) = console_call(
        &ctx,
        "POST",
        "/api/platform/login",
        None,
        Some(json!({"email": renamed, "password": PASSWORD})),
    )
    .await;
    assert_eq!(status, 401);
    assert_eq!(
        call("DELETE", on(other_id, ""), None).await.0,
        404,
        "già eliminato"
    );
    let (status, _, _) = call(
        "POST",
        "/api/platform/operators".into(),
        Some(json!({"name": "Olga Ritorna", "email": renamed})),
    )
    .await;
    assert_eq!(status, 201);

    assert_eq!(
        actions(&ctx, &me).await,
        [
            "operator.deactivate",
            "operator.activate",
            "operator.reset_2fa",
            "operator.update",
            "operator.delete",
            "operator.invite"
        ]
    );
    let (_, log, _) = call(
        "GET",
        format!("/api/platform/operator-actions?operator={my_id}&target_type=operator"),
        None,
    )
    .await;
    assert_eq!(log["total"], 6);
    assert_eq!(log["items"][1]["action"], "operator.delete");
    assert_eq!(log["items"][1]["target_name"], "Olga Rinominata");
    assert_eq!(log["items"][1]["details"]["email"], renamed.as_str());
}

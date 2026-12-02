//! Email in HTML: ogni notifica parte col testo di sistema nel template email; l'ente ne fa un
//! modello, lo cambia, lo vede in anteprima, e le email partono con quello.

use crate::common::{Ctx, login, send, setup};
use app::mail::Mailer;
use app::tenancy::begin;
use app::worker;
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

#[laravel::test]
async fn modello_di_una_notifica(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let notices = call(&ctx, &c, "GET", "/api/email-notices", None).await;
    let magic = notices
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["code"] == "auth-magic-link")
        .unwrap()
        .clone();
    assert_eq!(magic["version"], Value::Null, "di base il testo di sistema");
    assert_eq!(magic["name"], "Link di accesso");
    assert!(magic["description"].as_str().unwrap().contains("15 minuti"));
    let names: Vec<&str> = magic["placeholders"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["link", "name", "tenant", "subject", "org"]);
    assert!(
        magic["placeholders"][0]["description"]
            .as_str()
            .unwrap()
            .contains("link")
    );

    let made = call(
        &ctx,
        &c,
        "POST",
        "/api/email-notices/auth-magic-link/customize",
        None,
    )
    .await;
    assert_eq!(made.status, StatusCode::NO_CONTENT);
    let detail = call(
        &ctx,
        &c,
        "GET",
        "/api/document-templates/auth-magic-link",
        None,
    )
    .await;
    let t = &detail.body["template"];
    assert_eq!(
        (t["kind"].as_str(), t["parent_code"].as_str()),
        (Some("email"), Some("email"))
    );
    assert!(
        t["subject"].as_str().unwrap().contains("{{ tenant }}"),
        "{t}"
    );
    assert!(
        t["html"]
            .as_str()
            .unwrap()
            .contains("<a href=\"{{ link }}\">"),
        "{t}"
    );

    let path = "/api/document-templates/auth-magic-link/versions";
    let version = |body: Value| call(&ctx, &c, "POST", path, Some(body));
    let wrong = version(
        json!({"name": "Accesso", "subject": "Entra", "paper": "a4", "parent_code": "email",
        "html": "<p>x</p>"}),
    )
    .await;
    assert_eq!(
        wrong.body["error"]["code"], "template.invalid",
        "le email non hanno formato"
    );
    let wrong = version(
        json!({"name": "Accesso", "subject": "Entra", "parent_code": "carta-intestata",
        "html": "<p>x</p>"}),
    )
    .await;
    assert!(
        wrong.body["error"]["detail"]
            .as_str()
            .unwrap()
            .contains("non è un template delle email"),
        "{}",
        wrong.body
    );
    let wrong =
        version(json!({"name": "Accesso", "parent_code": "email", "html": "<p>x</p>"})).await;
    assert_eq!(
        wrong.body["error"]["code"], "template.invalid",
        "senza oggetto"
    );
    let html = "<p>Ciao {{ name }}, <a href=\"{{ link }}\">entra da qui</a>.</p>";
    let saved = version(
        json!({"name": "Accesso", "subject": "Entra in {{ tenant }}", "parent_code": "email",
        "html": html}),
    )
    .await;
    assert_eq!(saved.status, StatusCode::CREATED, "{}", saved.body);

    let preview = call(
        &ctx,
        &c,
        "POST",
        "/api/document-templates/preview",
        Some(json!({"kind": "email",
        "code": "auth-magic-link", "subject": "Entra in {{ tenant }}", "parent_code": "email",
        "html": html, "format": "html"})),
    )
    .await;
    let page = String::from_utf8_lossy(&preview.raw);
    assert!(
        page.contains("Ciao [name]") && page.contains("max-width: 600px"),
        "{page}"
    );
    let layout = call(
        &ctx,
        &c,
        "POST",
        "/api/document-templates/preview",
        Some(json!({"kind": "email_layout",
        "code": "email", "html": "<div>{{ subject }}</div>{{ content }}", "format": "html"})),
    )
    .await;
    assert!(String::from_utf8_lossy(&layout.raw).contains("qui va il testo della notifica"));

    // l'email parte col modello: nessun errore di composizione
    send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/auth/magic-link",
        None,
        Some(json!({"email": "anna@example.org"})),
    )
    .await;
    let tenant: Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut status = String::new();
    for _ in 0..50 {
        let mut tx = begin(&ctx.pool, tenant).await.unwrap();
        status = sqlx::query_scalar("select status from message where recipient = 'anna@example.org' order by queued_at desc limit 1")
            .fetch_one(&mut *tx)
            .await
            .unwrap();
        drop(tx);
        if status != "queued" {
            break;
        }
        worker::run_next_for(&ctx.pool, &Mailer::Log, Some(tenant))
            .await
            .unwrap();
    }
    assert_eq!(status, "sent");
}

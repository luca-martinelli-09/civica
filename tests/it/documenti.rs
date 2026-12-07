//! Documenti a scadenza: semaforo nell'elenco, avviso al tutore 15 giorni prima, una volta sola;
//! un certificato rinnovato toglie l'avviso.

use crate::common::{Ctx, login, send, setup};
use app::models::{Media, Message};
use app::tenancy;
use axum::http::StatusCode;
use chrono::Duration;
use serde_json::{Value, json};
use uuid::Uuid;

async fn call(
    ctx: &Ctx,
    cookie: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, method, &ctx.a, path, Some(cookie), body).await
}

fn id(res: &crate::common::Resp) -> String {
    assert!(res.status.is_success(), "{} {}", res.status, res.body);
    res.body["id"].as_str().unwrap().to_owned()
}

#[laravel::test]
async fn certificato_in_scadenza(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let certificato = id(&call(&ctx, &c, "POST", "/api/document-types", Some(json!({"code": "certificato-medico",
        "name": "Certificato medico", "has_expiry": true, "privacy_class": "special", "reminder_days": [30, 15, 0], "active": true}))).await);
    let figlio = id(&call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Sole", "birth_date": "2015-02-01"})),
    )
    .await);
    let mamma = id(&call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ada", "last_name": "Sole", "email": "ada.sole@example.org"})),
    )
    .await);
    call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mamma, "ward_id": figlio, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await;

    let missing = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{figlio}/documents"),
        Some(json!({"document_type_id": certificato})),
    )
    .await;
    assert_eq!(missing.body["error"]["code"], "document.expiry_required");
    let today = app::tenancy::today_offline();
    id(&call(&ctx, &c, "POST", &format!("/api/persons/{figlio}/documents"), Some(json!({"document_type_id": certificato,
        "issued_on": today - Duration::days(350), "expires_on": today + Duration::days(15), "attrs": {"sport": "nuoto"}}))).await);

    let list = call(&ctx, &c, "GET", "/api/persons?q=sole%20leo", None).await;
    assert_eq!(list.body["items"][0]["document_light"], "expiring");
    let docs = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{figlio}/documents"),
        None,
    )
    .await;
    assert_eq!(
        (
            docs.body[0]["light"].as_str(),
            docs.body[0]["current"].as_bool()
        ),
        (Some("expiring"), Some(true))
    );

    let tenant = ctx.tenant(&ctx.a).await;
    let messages = || async move {
        tenancy::run(tenant, async || {
            Message::query()
                .filter(Message::template.eq("document-expiring"))
                .filter(Message::recipient.eq("ada.sole@example.org"))
                .count()
                .await
        })
        .await
        .unwrap()
    };
    app::actions::documents::send_reminders().await.unwrap();
    assert_eq!(
        messages().await,
        1,
        "avviso alla mamma, che riceve le comunicazioni"
    );
    app::actions::documents::send_reminders().await.unwrap();
    assert_eq!(messages().await, 1, "una volta sola");

    // rinnovato: il semaforo torna verde
    id(&call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{figlio}/documents"),
        Some(json!({"document_type_id": certificato,
        "issued_on": today, "expires_on": today + Duration::days(365)})),
    )
    .await);
    let list = call(&ctx, &c, "GET", "/api/persons?q=sole%20leo", None).await;
    assert_eq!(list.body["items"][0]["document_light"], "ok");
    let docs = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{figlio}/documents"),
        None,
    )
    .await;
    assert_eq!(docs.body.as_array().unwrap().len(), 2);
    let res = call(
        &ctx,
        &c,
        "POST",
        &format!(
            "/api/documents/{}/verify",
            docs.body[0]["id"].as_str().unwrap()
        ),
        None,
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
}

/// PUT o GET del file di un documento col corpo grezzo; stato, tipo e byte della risposta.
async fn file(
    ctx: &Ctx,
    cookie: &str,
    method: &str,
    path: &str,
    body: &'static [u8],
) -> (StatusCode, String, Vec<u8>) {
    use axum::body::Body;
    use axum::http::{Request, header};
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, format!("{}.localhost", ctx.a))
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(body))
        .unwrap();
    let res = ctx.app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let kind = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    (
        status,
        kind,
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
}

const PDF: &[u8] = b"%PDF-1.4\n% certificato di prova\n%%EOF\n";

#[laravel::test]
async fn certificato_caricato_cifrato_e_letto(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let certificato = id(&call(&ctx, &c, "POST", "/api/document-types", Some(json!({"code": "certificato",
        "name": "Certificato medico", "has_expiry": false, "privacy_class": "special", "reminder_days": [], "active": true}))).await);
    let figlio = id(&call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Sole", "birth_date": "2015-02-01"})),
    )
    .await);
    let mamma = id(&call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ada", "last_name": "Sole", "email": "ada.sole@example.org"})),
    )
    .await);
    call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mamma, "ward_id": figlio, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await;
    let doc = id(&call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{figlio}/documents"),
        Some(json!({"document_type_id": certificato})),
    )
    .await);

    // solo PDF e immagini, riconosciuti dai byte
    let (status, _, body) = file(
        &ctx,
        &c,
        "PUT",
        &format!("/api/documents/{doc}/file?name=a.html"),
        b"<html><script>x</script>",
    )
    .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "{}",
        String::from_utf8_lossy(&body)
    );
    let (status, _, _) = file(
        &ctx,
        &c,
        "PUT",
        &format!("/api/documents/{doc}/file?name=certificato%20Leo.pdf"),
        PDF,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let list = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{figlio}/documents"),
        None,
    )
    .await;
    assert_eq!(list.body[0]["file_name"], "certificato Leo.pdf");

    // il file sta sul disco di Laravel, cifrato: nel database solo il percorso
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    let file_row = tenancy::run(tenant, async || Media::query().first_or_fail().await)
        .await
        .unwrap();
    let (encrypted, path) = (file_row.encrypted, file_row.path);
    assert!(
        path.starts_with(&format!("enti/{tenant}/documenti/")),
        "{path}"
    );
    let data = laravel::storage::get(&path).await.unwrap();
    assert!(encrypted && !data.windows(4).any(|w| w == b"%PDF"));
    let reads = || {
        tenancy::run(tenant, async || {
            use app::sql::Fetch as _;
            app::sql::query(
                "select count(*) from audit_log where action = 'read' and entity_id = $1::uuid",
            )
            .bind(&figlio)
            .scalar_one::<i64>()
            .await
        })
    };
    let before = reads().await.unwrap();
    let (status, kind, bytes) =
        file(&ctx, &c, "GET", &format!("/api/documents/{doc}/file"), b"").await;
    assert_eq!(
        reads().await.unwrap(),
        before + 1,
        "la lettura del particolare è nell'audit"
    );
    assert_eq!(
        (status, kind.as_str(), bytes.as_slice()),
        (StatusCode::OK, "application/pdf", PDF)
    );

    // dal portale la mamma carica il certificato nuovo del figlio, ma non tocca quello verificato
    let m = crate::portale::account_for(&ctx, &c, &mamma, "ada.sole@example.org").await;
    let nuovo = id(&call(
        &ctx,
        &m,
        "POST",
        &format!("/api/portal/people/{figlio}/documents"),
        Some(json!({"document_type_id": certificato})),
    )
    .await);
    let portal = |d: &str| format!("/api/portal/people/{figlio}/documents/{d}/file");
    let (status, _, _) = file(
        &ctx,
        &m,
        "PUT",
        &format!("{}?name=nuovo.pdf", portal(&nuovo)),
        PDF,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _, bytes) = file(&ctx, &m, "GET", &portal(&nuovo), b"").await;
    assert_eq!((status, bytes.as_slice()), (StatusCode::OK, PDF));
    assert_eq!(
        call(
            &ctx,
            &c,
            "POST",
            &format!("/api/documents/{doc}/verify"),
            None
        )
        .await
        .status,
        StatusCode::NO_CONTENT
    );
    let (status, _, _) = file(
        &ctx,
        &m,
        "PUT",
        &format!("{}?name=x.pdf", portal(&doc)),
        PDF,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "un documento verificato non si sostituisce"
    );
    // né i documenti di chi non è della famiglia
    let altro = id(&call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ugo", "last_name": "Neri"})),
    )
    .await);
    let (status, _, _) = file(
        &ctx,
        &m,
        "GET",
        &format!("/api/portal/people/{altro}/documents/{doc}/file"),
        b"",
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

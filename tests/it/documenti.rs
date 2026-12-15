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

    // l'anteprima: col giorno 0 fra quindici giorni, e a chi arriva
    let preview = |body: Value| call(&ctx, &c, "POST", "/api/reminders/preview", Some(body));
    let next = preview(json!({"days": 15})).await;
    assert_eq!(next.body.as_array().unwrap().len(), 1, "{}", next.body);
    assert_eq!(next.body[0]["on"], json!(today + Duration::days(15)));
    assert_eq!(next.body[0]["template"], "document-expiring");
    assert_eq!(next.body[0]["recipients"], json!(["ada.sole@example.org"]));
    // i giorni che si stanno scrivendo contano al posto dei salvati, senza mandare nulla
    let draft =
        preview(json!({"days": 0, "document_type_id": certificato, "reminder_days": [16]})).await;
    assert_eq!(draft.body.as_array().unwrap().len(), 1, "{}", draft.body);
    assert_eq!(messages().await, 1);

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
            "/api/documents/{}/verification",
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
            &format!("/api/documents/{doc}/verification"),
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

#[laravel::test]
async fn documento_come_link(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let tipo = id(&call(&ctx, &c, "POST", "/api/document-types", Some(json!({"code": "modulo-tesseramento",
        "name": "Modulo tesseramento", "has_expiry": false, "privacy_class": "common", "reminder_days": [], "active": true}))).await);
    let special = id(&call(&ctx, &c, "POST", "/api/document-types", Some(json!({"code": "certificato",
        "name": "Certificato medico", "has_expiry": false, "privacy_class": "special", "reminder_days": [], "active": true}))).await);
    let persona = id(&call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Sole", "birth_date": "2015-02-01"})),
    )
    .await);
    let new_doc = async |t: &str| {
        id(&call(
            &ctx,
            &c,
            "POST",
            &format!("/api/persons/{persona}/documents"),
            Some(json!({"document_type_id": t})),
        )
        .await)
    };
    let put = async |doc: &str, link: &str| {
        call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/documents/{doc}"),
            Some(json!({"link_url": link, "portal_hidden": false})),
        )
        .await
    };
    let listed = async |doc: &str| {
        let list = call(
            &ctx,
            &c,
            "GET",
            &format!("/api/persons/{persona}/documents"),
            None,
        )
        .await;
        list.body
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["id"] == doc)
            .unwrap()
            .clone()
    };

    let doc = new_doc(&tipo).await;
    let res = put(&doc, "  https://drive.google.com/file/d/abc/view ").await;
    assert_eq!(res.status, StatusCode::NO_CONTENT, "{}", res.body);
    let d = listed(&doc).await;
    assert_eq!(d["link_url"], "https://drive.google.com/file/d/abc/view");
    assert_eq!(d["portal_hidden"], false);

    let lungo = format!("https://a.it/{}", "x".repeat(2050));
    for bad in [
        "javascript:alert(1)",
        "http://drive.google.com/x",
        "https://",
        &lungo,
    ] {
        let res = put(&doc, bad).await;
        assert_eq!(res.status, StatusCode::BAD_REQUEST, "{bad}");
        assert_eq!(res.body["error"]["code"], "document.link_invalid", "{bad}");
    }
    assert_eq!(
        put(&doc, "HTTPS://Drive.Google.com/x").await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(listed(&doc).await["link_url"], "https://drive.google.com/x");
    assert_eq!(put(&doc, "").await.status, StatusCode::NO_CONTENT);
    assert!(listed(&doc).await["link_url"].is_null());

    // un file e un link non stanno insieme
    let (status, _, _) = file(
        &ctx,
        &c,
        "PUT",
        &format!("/api/documents/{doc}/file?name=a.pdf"),
        PDF,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let res = put(&doc, "https://a.it/x").await;
    assert_eq!(res.body["error"]["code"], "document.file_or_link");
    let altro = new_doc(&tipo).await;
    assert_eq!(
        put(&altro, "https://a.it/x").await.status,
        StatusCode::NO_CONTENT
    );
    let (status, _, body) = file(
        &ctx,
        &c,
        "PUT",
        &format!("/api/documents/{altro}/file?name=a.pdf"),
        PDF,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(String::from_utf8_lossy(&body).contains("document.file_or_link"));

    // il link di un documento particolare si vede solo con health_data.read
    let part = new_doc(&special).await;
    assert_eq!(
        put(&part, "https://a.it/sanitario").await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(listed(&part).await["link_url"], "https://a.it/sanitario");
    let role = id(&call(
        &ctx,
        &c,
        "POST",
        "/api/roles",
        Some(json!({"key": "segreteria", "name": "Segreteria",
        "permissions": ["person.read", "person.write"]})),
    )
    .await);
    let carla = id(&call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Carla", "last_name": "Neri", "email": "carla@example.org"})),
    )
    .await);
    let account = call(
        &ctx,
        &c,
        "POST",
        "/api/accounts/invitations",
        Some(json!({"person_id": carla})),
    )
    .await
    .body["account_id"]
        .as_str()
        .unwrap()
        .to_owned();
    call(
        &ctx,
        &c,
        "POST",
        "/api/role-assignments",
        Some(json!({"account_id": account, "role_id": role})),
    )
    .await;
    crate::common::activate(
        ctx.tenant(&ctx.a).await,
        Uuid::parse_str(&account).unwrap(),
        "password-di-carla",
    )
    .await;
    let c2 = login(&ctx.app, &ctx.a, "carla@example.org", "password-di-carla")
        .await
        .session_cookie
        .unwrap();
    let list = call(
        &ctx,
        &c2,
        "GET",
        &format!("/api/persons/{persona}/documents"),
        None,
    )
    .await;
    let d = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == part.as_str())
        .unwrap();
    assert!(d["link_url"].is_null());

    // chi non vede il link non lo cancella: da lui cambia solo portal_hidden
    let res = call(
        &ctx,
        &c2,
        "PUT",
        &format!("/api/documents/{part}"),
        Some(json!({"link_url": null, "portal_hidden": true})),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT, "{}", res.body);
    let d = listed(&part).await;
    assert_eq!(d["link_url"], "https://a.it/sanitario");
    assert_eq!(d["portal_hidden"], true);

    // un link nuovo da chi non ha il permesso è un rifiuto, non un 204 che lo ignora
    let res = call(
        &ctx,
        &c2,
        "PUT",
        &format!("/api/documents/{part}"),
        Some(json!({"link_url": "https://a.it/altro", "portal_hidden": true})),
    )
    .await;
    assert_eq!(res.status, StatusCode::FORBIDDEN, "{}", res.body);
    assert_eq!(listed(&part).await["link_url"], "https://a.it/sanitario");
}

#[laravel::test]
async fn documento_nascosto_nel_portale(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let tipo = id(&call(&ctx, &c, "POST", "/api/document-types", Some(json!({"code": "modulo",
        "name": "Modulo", "has_expiry": false, "privacy_class": "common", "reminder_days": [], "active": true}))).await);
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
    let new_doc = async || {
        id(&call(
            &ctx,
            &c,
            "POST",
            &format!("/api/persons/{figlio}/documents"),
            Some(json!({"document_type_id": tipo})),
        )
        .await)
    };
    let nascosto = new_doc().await;
    let visibile = new_doc().await;
    let (status, _, _) = file(
        &ctx,
        &c,
        "PUT",
        &format!("/api/documents/{nascosto}/file?name=a.pdf"),
        PDF,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let light = async || {
        let res = call(&ctx, &c, "GET", "/api/persons?q=Leo", None).await;
        res.body["items"][0]["document_light"].clone()
    };
    let prima = light().await;
    let res = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/documents/{nascosto}"),
        Some(json!({"link_url": null, "portal_hidden": true})),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT, "{}", res.body);

    let m = crate::portale::account_for(&ctx, &c, &mamma, "ada.sole@example.org").await;
    let list = call(
        &ctx,
        &m,
        "GET",
        &format!("/api/portal/people/{figlio}/documents"),
        None,
    )
    .await;
    let ids: Vec<_> = list.body["documents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["id"].clone())
        .collect();
    assert_eq!(ids, [json!(visibile)]);
    let portal = |d: &str| format!("/api/portal/people/{figlio}/documents/{d}/file");
    let (status, _, _) = file(&ctx, &m, "GET", &portal(&nascosto), b"").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = file(
        &ctx,
        &m,
        "PUT",
        &format!("{}?name=x.pdf", portal(&nascosto)),
        PDF,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // il back-office li vede tutti e due; il nascosto conta nel semaforo
    let staff = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{figlio}/documents"),
        None,
    )
    .await;
    let staff = staff.body.as_array().unwrap();
    assert_eq!(staff.len(), 2);
    let n = staff.iter().find(|d| d["id"] == nascosto.as_str()).unwrap();
    assert_eq!(n["portal_hidden"], true);
    assert_eq!(light().await, prima);

    // dal portale non si carica un file su un documento visibile che ha un link
    call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/documents/{visibile}"),
        Some(json!({"link_url": "https://a.it/x", "portal_hidden": false})),
    )
    .await;
    let (status, _, body) = file(
        &ctx,
        &m,
        "PUT",
        &format!("{}?name=x.pdf", portal(&visibile)),
        PDF,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(String::from_utf8_lossy(&body).contains("document.file_or_link"));
}

#[laravel::test]
async fn nascondere_il_piu_recente_non_rende_corrente_il_vecchio(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let tipo = id(&call(&ctx, &c, "POST", "/api/document-types", Some(json!({"code": "modulo",
        "name": "Modulo", "has_expiry": true, "privacy_class": "common", "reminder_days": [], "active": true}))).await);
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
    let new_doc = async |scade: &str| {
        id(&call(
            &ctx,
            &c,
            "POST",
            &format!("/api/persons/{figlio}/documents"),
            Some(json!({"document_type_id": tipo, "issued_on": "2020-01-01", "expires_on": scade})),
        )
        .await)
    };
    let vecchio = new_doc("2030-01-01").await;
    let nuovo = new_doc("2031-01-01").await;
    call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/documents/{nuovo}"),
        Some(json!({"link_url": null, "portal_hidden": true})),
    )
    .await;
    let m = crate::portale::account_for(&ctx, &c, &mamma, "ada.sole@example.org").await;
    let list = call(
        &ctx,
        &m,
        "GET",
        &format!("/api/portal/people/{figlio}/documents"),
        None,
    )
    .await;
    // il nascosto è assente ma conta: il più vecchio non diventa quello corrente
    let docs = list.body["documents"].as_array().unwrap();
    assert!(docs.iter().all(|d| d["id"] != nuovo.as_str()));
    let v = docs.iter().find(|d| d["id"] == vecchio.as_str()).unwrap();
    assert_eq!(v["current"], false, "{}", list.body);
}

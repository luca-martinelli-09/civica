//! Identità visiva: colori con controllo del contrasto, logo verificato dai byte, carta intestata
//! nei documenti; un documento emesso conserva il logo con cui è nato senza ricopiarlo.

use crate::common::{Ctx, login, send, setup};
use app::tenancy::begin;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

/// PNG 1×1 trasparente.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0x00, 0x01, 0x00, 0x00,
    0x05, 0x00, 0x01, 0x0d, 0x0a, 0x2d, 0xb4, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae,
    0x42, 0x60, 0x82,
];

async fn call(
    ctx: &Ctx,
    cookie: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, method, &ctx.a, path, Some(cookie), body).await
}

async fn logo(ctx: &Ctx, cookie: &str, entity: &str, bytes: &'static [u8]) -> StatusCode {
    let req = Request::put(format!("/api/legal-entities/{entity}/branding/logo"))
        .header(header::HOST, format!("{}.localhost", ctx.a))
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(bytes))
        .unwrap();
    let res = ctx.app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    res.into_body().collect().await.unwrap();
    status
}

#[laravel::test]
async fn colori_logo_e_carta_intestata(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let entity = call(&ctx, &c, "POST", "/api/legal-entities", Some(json!({"code": "banda", "name": "Banda di Prova APS",
        "legal_form": "aps", "tax_code": "01234567897", "address": "Piazza Vittoria 1, Sona", "fiscal_year_start_month": 1,
        "registrations": [{"registry": "runts", "number": "12345"}]}))).await;
    assert_eq!(entity.status, StatusCode::CREATED, "{}", entity.body);
    let entity = entity.body["id"].as_str().unwrap().to_owned();

    let list = call(&ctx, &c, "GET", "/api/branding", None).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    assert_eq!(list.body[0]["primary_color"], "#1f1d1a");
    assert_eq!(list.body[0]["text_on_primary"], "#ffffff");

    let path = format!("/api/legal-entities/{entity}/branding");
    let yellow = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"primary_color": "#f5d000", "secondary_color": "#6b655c"})),
    )
    .await;
    assert_eq!(yellow.body["error"]["code"], "branding.contrast_low");
    let bad = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"primary_color": "red", "secondary_color": "#6b655c"})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "branding.color_invalid");
    let ok = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"primary_color": "#0B5394", "secondary_color": "#6b655c"})),
    )
    .await;
    assert_eq!(ok.status, StatusCode::NO_CONTENT);

    assert_eq!(
        logo(&ctx, &c, &entity, b"GIF89a....").await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        logo(&ctx, &c, &entity, b"<svg><script>alert(1)</script></svg>").await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(logo(&ctx, &c, &entity, PNG).await, StatusCode::NO_CONTENT);
    let list = call(&ctx, &c, "GET", "/api/branding", None).await;
    assert_eq!(list.body[0]["primary_color"], "#0b5394");
    assert!(
        list.body[0]["logo"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,iVBOR")
    );

    // la lettera predefinita porta la carta intestata con logo, colore e registri
    let letter = call(&ctx, &c, "GET", "/api/document-templates/lettera", None).await;
    let preview = call(
        &ctx,
        &c,
        "POST",
        "/api/document-templates/preview",
        Some(json!({"kind": "letter", "paper": "a4", "parent_code": letter.body["template"]["parent_code"],
        "html": letter.body["template"]["html"], "format": "html"})),
    )
    .await;
    let page = String::from_utf8(preview.raw).unwrap();
    // nell'attributo lo slash arriva come entità, il browser lo decodifica
    assert!(page.contains("png;base64,iVBOR"), "{page}");
    assert!(
        page.contains("#0b5394")
            && page.contains("RUNTS 12345")
            && page.contains("Banda di Prova APS")
    );

    // il documento emesso nomina il logo per impronta; toglierlo dopo non cambia il documento
    let person = call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Sole"})),
    )
    .await;
    let person = person.body["id"].as_str().unwrap().to_owned();
    let doc = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{person}/issued-documents"),
        Some(json!({"code": "lettera"})),
    )
    .await;
    assert_eq!(doc.status, StatusCode::CREATED);
    let tenant: uuid::Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = begin(&ctx.pool, tenant).await.unwrap();
    let data: Value = sqlx::query_scalar("select data from issued_document where id = $1::uuid")
        .bind(doc.body["id"].as_str().unwrap())
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    drop(tx);
    assert_eq!(data["org"]["logo_sha256"].as_str().unwrap().len(), 64);
    assert!(
        !data.to_string().contains("base64"),
        "i byte del logo non si ricopiano nel documento"
    );
    let removed = call(&ctx, &c, "DELETE", &format!("{path}/logo"), None).await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    let list = call(&ctx, &c, "GET", "/api/branding", None).await;
    assert!(list.body[0]["logo"].is_null());
}

/// Firme del presidente e del segretario: caricate come il logo, nei modelli con
/// `{{ president_signature }}`; il documento emesso tiene quella che aveva.
#[laravel::test]
async fn firme_nei_documenti(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let entity = call(
        &ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(json!({"code": "banda", "name": "Banda di Prova APS",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await
    .body["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let upload = |role: &'static str, bytes: Vec<u8>| {
        let (ctx, c, path) = (
            &ctx,
            c.clone(),
            format!("/api/legal-entities/{entity}/branding/signatures/{role}"),
        );
        async move {
            crate::common::send_raw(&ctx.app, "PUT", &ctx.a, &path, Some(&c), bytes)
                .await
                .status
        }
    };
    assert_eq!(
        upload("treasurer", PNG.to_vec()).await,
        StatusCode::NOT_FOUND,
        "solo presidente e segretario"
    );
    assert_eq!(
        upload("president", b"GIF89a....".to_vec()).await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        upload("president", PNG.to_vec()).await,
        StatusCode::NO_CONTENT
    );
    let list = call(&ctx, &c, "GET", "/api/branding", None).await;
    let mine = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["legal_entity_id"] == entity.as_str())
        .unwrap()
        .clone();
    assert!(
        mine["president_signature"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,")
    );
    assert!(mine["secretary_signature"].is_null());

    let html = "<p>Il presidente</p>{{ president_signature }}<p>Il segretario</p>{{ secretary_signature }}";
    let preview = call(
        &ctx,
        &c,
        "POST",
        "/api/document-templates/preview",
        Some(json!({"kind": "letter", "paper": "a4", "html": html, "format": "html"})),
    )
    .await;
    let page = String::from_utf8(preview.raw).unwrap();
    assert_eq!(
        page.matches("<img src=\"data:image/png;base64,").count(),
        1,
        "solo la firma che c'è: {page}"
    );

    // emessa con la firma di adesso, la tiene anche se poi la firma si toglie
    ok_status(
        call(
            &ctx,
            &c,
            "POST",
            "/api/document-templates",
            Some(json!({"code": "dichiarazione", "kind": "letter",
        "name": "Dichiarazione", "paper": "a4", "html": html})),
        )
        .await
        .status,
    );
    let person = call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Sole"})),
    )
    .await
    .body["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let doc = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{person}/issued-documents"),
        Some(json!({"code": "dichiarazione"})),
    )
    .await;
    ok_status(doc.status);
    assert_eq!(
        call(
            &ctx,
            &c,
            "DELETE",
            &format!("/api/legal-entities/{entity}/branding/signatures/president"),
            None
        )
        .await
        .status,
        StatusCode::NO_CONTENT
    );
    let tenant: uuid::Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = begin(&ctx.pool, tenant).await.unwrap();
    let kept: Option<String> = sqlx::query_scalar(
        "select data -> 'org' ->> 'president_signature_sha256' from issued_document where id = $1",
    )
    .bind(uuid::Uuid::parse_str(doc.body["id"].as_str().unwrap()).unwrap())
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    drop(tx);
    assert!(
        kept.is_some_and(|s| s.len() == 64),
        "il documento nomina la firma per impronta"
    );
}

fn ok_status(s: StatusCode) {
    assert!(s.is_success(), "{s}");
}

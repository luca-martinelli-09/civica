//! Identità visiva: colori con controllo del contrasto, logo verificato dai byte, carta intestata
//! nei documenti; un documento emesso conserva il logo con cui è nato senza ricopiarlo.

use crate::common::{Ctx, login, send, send_raw, setup};
use app::sql::{self, Fetch as _};
use app::tenancy;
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

    // senza un colore suo l'entità segue quello dell'ente, scurito se sulla carta non si legge
    let color = async || {
        let b = call(&ctx, &c, "GET", "/api/branding", None).await.body[0].clone();
        (b["primary_color"].clone(), b["own_color"].clone())
    };
    for (accent, expected) in [("#0a7d5a", json!("#0a7d5a")), ("#1f45b4", json!("#1f1d1a"))] {
        let theme = json!({"palette": "carta", "accent": accent});
        let saved = call(&ctx, &c, "PUT", "/api/tenant/theme", Some(theme)).await;
        assert_eq!(saved.status, StatusCode::NO_CONTENT);
        assert_eq!(color().await, (expected, json!(false)));
    }
    let theme = json!({"palette": "carta", "accent": "#f5d000"});
    call(&ctx, &c, "PUT", "/api/tenant/theme", Some(theme)).await;
    let (inherited, _) = color().await;
    assert_ne!(inherited, "#f5d000");
    let preview = async || {
        let body = json!({"kind": "letter", "paper": "a4", "html": "{{ org.primary_color }}", "format": "html"});
        let path = "/api/document-templates/preview";
        String::from_utf8(call(&ctx, &c, "POST", path, Some(body)).await.raw).unwrap()
    };
    let page = preview().await;
    assert!(page.contains(inherited.as_str().unwrap()), "{page}");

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
    assert_eq!(color().await, (json!("#0b5394"), json!(true)));
    let back = Some(json!({"primary_color": null, "secondary_color": "#6b655c"}));
    call(&ctx, &c, "PUT", &path, back).await;
    assert_eq!(color().await, (inherited, json!(false)));
    let own = Some(json!({"primary_color": "#0b5394", "secondary_color": "#6b655c"}));
    call(&ctx, &c, "PUT", &path, own).await;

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
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let data = tenancy::run(tenant, async || {
        let data: Value = sql::query("select data from issued_document where id = $1::uuid")
            .bind(doc.body["id"].as_str().unwrap())
            .scalar_one()
            .await?;
        Ok::<_, laravel::Error>(data)
    })
    .await
    .unwrap();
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
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let kept = tenancy::run(tenant, async || {
        let kept: Option<String> = sql::query(
            "select data -> 'org' ->> 'president_signature_sha256' from issued_document where id = $1",
        )
        .bind(uuid::Uuid::parse_str(doc.body["id"].as_str().unwrap()).unwrap())
        .scalar_one().await?;
        Ok::<_, laravel::Error>(kept)
    })
    .await
    .unwrap();
    assert!(
        kept.is_some_and(|s| s.len() == 64),
        "il documento nomina la firma per impronta"
    );
}

fn ok_status(s: StatusCode) {
    assert!(s.is_success(), "{s}");
}

#[laravel::test]
async fn tema_icona_e_manifest(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let get = |slug: String, path: &'static str| {
        let ctx = &ctx;
        async move { send(&ctx.app, "GET", &slug, path, None, None).await }
    };
    let theme = get(ctx.a.clone(), "/api/site").await.body["theme"].clone();
    assert_eq!(
        theme,
        json!({"palette": "carta", "accent": "#1f45b4", "icon": null})
    );

    let put = |body: Value| call(&ctx, &c, "PUT", "/api/tenant/theme", Some(body));
    let bad = put(json!({"palette": "mare", "accent": "#+f+f+f"})).await;
    assert_eq!(bad.body["error"]["code"], "branding.color_invalid");
    assert_eq!(
        put(json!({"palette": "fluo", "accent": "#0a7d5a"}))
            .await
            .status,
        400
    );
    assert_eq!(
        put(json!({"palette": "mare", "accent": "#0A7D5A"}))
            .await
            .status,
        204
    );

    // senza icona c'è l'iniziale, anche nel manifest
    let manifest = get(ctx.a.clone(), "/api/site/manifest").await;
    let manifest: Value = serde_json::from_slice(&manifest.raw).unwrap();
    assert_eq!(manifest["theme_color"], "#0a7d5a");
    assert_eq!(manifest["icons"][0]["type"], "image/svg+xml");
    let icon = get(ctx.a.clone(), "/api/site/icon").await;
    assert!(String::from_utf8(icon.raw).unwrap().contains("#0a7d5a"));

    // solo un PNG di 512 pixel
    let png = |side: u32| {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend([side.to_be_bytes(), side.to_be_bytes()].concat());
        b
    };
    let upload = |cookie: Option<String>, bytes: Vec<u8>| {
        let ctx = &ctx;
        async move {
            let path = "/api/tenant/theme/icon";
            send_raw(&ctx.app, "PUT", &ctx.a, path, cookie.as_deref(), bytes)
                .await
                .status
        }
    };
    assert_eq!(upload(Some(c.clone()), png(64)).await, 400);
    assert_eq!(upload(None, png(512)).await, 401);
    assert_eq!(upload(Some(c.clone()), png(512)).await, 204);
    assert_eq!(get(ctx.a.clone(), "/api/site/icon").await.raw, png(512));
    let theme = get(ctx.a.clone(), "/api/site").await.body["theme"].clone();
    assert_eq!(
        (theme["palette"].as_str(), theme["icon"].is_string()),
        (Some("mare"), true),
        "l'icona non tocca i colori"
    );
    let other = get(ctx.b.clone(), "/api/site").await.body["theme"].clone();
    assert_eq!(other["palette"], "carta", "il tema è del solo ente");

    let gone = call(&ctx, &c, "DELETE", "/api/tenant/theme/icon", None).await;
    assert_eq!(gone.status, 204);
    let theme = get(ctx.a.clone(), "/api/site").await.body["theme"].clone();
    assert!(theme["icon"].is_null());
}

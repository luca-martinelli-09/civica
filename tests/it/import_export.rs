//! Import di persone da CSV con anteprima degli errori, esportazione in CSV e in Excel con date
//! vere, riga di registro per ogni esportazione.

use crate::common::{login, send, setup};
use app::tabular::{Cell, read};
use app::tenancy::begin;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;
use uuid::Uuid;

const FILE: &str = "\u{feff}Cognome;Nome;Codice fiscale;Data di nascita;Telefono;Tessera
Bianchi;Laura;BNCLRA12P45L781R;05/09/2012;333 123 4567;12
Rossi;Mario;RSSMRA85D09H501B;;;
Verdi;Anna;BNCLRA12P45L781R;;;
;Senza cognome;;;;
Neri;Paolo;;31/02/2010;;
Gialli;Ugo;;1990-03-04;+41 79 123 45 67;

";

async fn upload(ctx: &crate::common::Ctx, cookie: &str, dry_run: bool) -> (StatusCode, Value) {
    let req = Request::post(format!("/api/persons/import?dry_run={dry_run}"))
        .header(header::HOST, format!("{}.localhost", ctx.a))
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(FILE))
        .unwrap();
    let res = ctx.app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn download(ctx: &crate::common::Ctx, cookie: &str, query: &str) -> (StatusCode, Vec<u8>) {
    let req = Request::get(format!("/api/persons/export?{query}"))
        .header(header::HOST, format!("{}.localhost", ctx.a))
        .header(header::COOKIE, cookie)
        .body(Body::empty())
        .unwrap();
    let res = ctx.app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    (
        status,
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
}

#[laravel::test]
async fn import_con_anteprima_ed_esportazione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();

    let (status, preview) = upload(&ctx, &cookie, true).await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    assert_eq!(preview["ignored_columns"], serde_json::json!(["Tessera"]));
    let errors: Vec<(u64, Option<&str>)> = preview["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["line"].as_u64().unwrap(), r["error"].as_str()))
        .collect();
    assert_eq!(
        errors,
        [
            (2, None),
            (3, None),
            (4, Some("person.tax_code_taken")),
            (5, Some("person.name_required")),
            (6, Some("import.date_unreadable")),
            (7, None),
        ]
    );
    assert_eq!(
        (preview["valid"].as_u64(), preview["created"].as_u64()),
        (Some(3), Some(0))
    );
    assert_eq!(
        preview["rows"][1]["warning"], "person.tax_code_to_verify",
        "codice sbagliato: si importa da verificare"
    );
    let list = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/persons?q=bianchi",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(list.body["total"], 0, "l'anteprima non salva nulla");

    let (_, report) = upload(&ctx, &cookie, false).await;
    assert_eq!(report["created"], 3);
    let mario = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/persons?q=rossi%20mario",
        Some(&cookie),
        None,
    )
    .await;
    let mario = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!(
            "/api/persons/{}",
            mario.body["items"][0]["id"].as_str().unwrap()
        ),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(
        (
            mario.body["tax_code"].as_str(),
            mario.body["tax_code_status"].as_str()
        ),
        (Some("RSSMRA85D09H501B"), Some("to_verify"))
    );
    let laura = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/persons?q=bianchi",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(laura.body["items"][0]["phone"], "+393331234567");
    // lo stesso file una seconda volta non duplica chi ha il codice fiscale
    let (_, again) = upload(&ctx, &cookie, true).await;
    assert_eq!(again["rows"][0]["error"], "person.tax_code_taken");

    // Excel: date vere, intestazioni nella lingua dell'ente
    let (status, xlsx) = download(
        &ctx,
        &cookie,
        "format=xlsx&columns=last_name,birth_date&q=bianchi",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let rows = read(&xlsx).unwrap();
    assert_eq!(
        rows[0],
        vec![
            Cell::Text("Cognome".into()),
            Cell::Text("Data di nascita".into())
        ]
    );
    assert_eq!(
        rows[1][1],
        Cell::Date(chrono::NaiveDate::from_ymd_opt(2012, 9, 5).unwrap())
    );

    let (_, csv) = download(
        &ctx,
        &cookie,
        "format=csv&columns=first_name,city&sort=-last_name",
    )
    .await;
    let csv = String::from_utf8(csv).unwrap();
    assert!(csv.starts_with("\u{feff}Nome;Comune\n"), "{csv}");
    let (status, _) = download(&ctx, &cookie, "format=csv&columns=password_hash").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "solo colonne dell'elenco");

    // PDF: passa dal servizio PDF; senza servizio la risposta è 503, non un file rotto
    let (status, pdf) = download(&ctx, &cookie, "format=pdf&columns=last_name,first_name").await;
    if std::env::var("PDF_SERVICE_URL").is_ok() {
        assert_eq!(status, StatusCode::OK);
        assert!(pdf.starts_with(b"%PDF"));
    } else {
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    }

    let tenant: Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = begin(&ctx.pool, tenant).await.unwrap();
    let exports: i64 = sqlx::query_scalar("select count(*) from audit_log where action = 'export'")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(exports, 3);
}

#[laravel::test]
async fn etichette_degli_indirizzi(app: laravel::Application) {
    use crate::offerte::{call, ok};
    use serde_json::json;
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ada", "last_name": "Etichetta",
        "street": "Via Roma 1", "postal_code": "37060", "city": "Sona", "province": "vr"})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Bea", "last_name": "Etichetta"})),
    )
    .await);
    let rows = ok(call(&ctx, &c, "GET", "/api/persons/labels?q=etichetta", None).await);
    assert_eq!(
        rows.as_array().unwrap().len(),
        1,
        "solo chi ha l'indirizzo: {rows}"
    );
    assert_eq!(
        (
            &rows[0]["name"],
            &rows[0]["street"],
            &rows[0]["place"],
            &rows[0]["country"]
        ),
        (
            &json!("Ada Etichetta"),
            &json!("Via Roma 1"),
            &json!("37060 Sona (VR)"),
            &json!(null)
        )
    );
}

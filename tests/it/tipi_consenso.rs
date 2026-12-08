//! Tipi di consenso dell'ente: i cinque di sempre senza preparare nulla, quelli aggiunti, le
//! modifiche (nome, obbligatorio, archiviazione), i codici rifiutati, l'isolamento per ente e
//! l'audit.

use crate::common::{Ctx, login, send, setup};
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};

async fn call(
    ctx: &Ctx,
    cookie: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, method, &ctx.a, path, Some(cookie), body).await
}

fn ok(r: crate::common::Resp) -> Value {
    assert!(r.status.is_success(), "{} {}", r.status, r.body);
    r.body
}

async fn anna(ctx: &Ctx) -> String {
    login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap()
}

async fn kinds(ctx: &Ctx, c: &str) -> Vec<Value> {
    ok(call(ctx, c, "GET", "/api/consent-kinds", None).await)
        .as_array()
        .unwrap()
        .clone()
}

fn find<'a>(list: &'a [Value], code: &str) -> &'a Value {
    list.iter().find(|k| k["code"] == code).unwrap()
}

fn giornali() -> Value {
    json!({"code": "giornali", "name": "Foto sui giornali locali", "required": true})
}

#[laravel::test]
async fn elenco_di_partenza(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let list = kinds(&ctx, &c).await;
    let codes: Vec<&str> = list.iter().map(|k| k["code"].as_str().unwrap()).collect();
    assert_eq!(
        codes,
        [
            "privacy",
            "images",
            "regulation",
            "marketing",
            "code_of_conduct"
        ]
    );
    let required: Vec<bool> = list
        .iter()
        .map(|k| k["required"].as_bool().unwrap())
        .collect();
    assert_eq!(required, [true, false, true, false, false]);
    for k in &list {
        assert_eq!(k["builtin"], true);
        assert_eq!(k["archived"], false);
        assert_eq!(k["name"], Value::Null);
    }
}

#[laravel::test]
async fn tipo_aggiunto_rinominato_archiviato(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let created = call(&ctx, &c, "POST", "/api/consent-kinds", Some(giornali())).await;
    assert_eq!(created.status, 201, "{}", created.body);
    let list = kinds(&ctx, &c).await;
    assert_eq!(list.len(), 6);
    assert_eq!(
        list[5],
        json!({"code": "giornali", "name": "Foto sui giornali locali", "required": true,
            "builtin": false, "archived": false})
    );

    let change = call(
        &ctx,
        &c,
        "PUT",
        "/api/consent-kinds/giornali",
        Some(json!({"name": "Foto sui giornali", "required": false, "archived": true})),
    )
    .await;
    assert_eq!(change.status, 204, "{}", change.body);
    assert_eq!(
        kinds(&ctx, &c).await[5],
        json!({"code": "giornali", "name": "Foto sui giornali", "required": false,
            "builtin": false, "archived": true})
    );

    let missing = call(
        &ctx,
        &c,
        "PUT",
        "/api/consent-kinds/inesistente",
        Some(json!({"name": "Altro", "required": false, "archived": false})),
    )
    .await;
    assert_eq!(missing.status, 404, "{}", missing.body);
}

#[laravel::test]
async fn tipi_di_sempre_modificabili(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let put = |name: &str| json!({"name": name, "required": false, "archived": false});
    let r = call(
        &ctx,
        &c,
        "PUT",
        "/api/consent-kinds/regulation",
        Some(put("Regolamento interno")),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let list = kinds(&ctx, &c).await;
    assert_eq!(list.len(), 5);
    let regulation = find(&list, "regulation");
    assert_eq!(regulation["name"], "Regolamento interno");
    assert_eq!(regulation["required"], false);
    assert_eq!(regulation["builtin"], true);

    // nome vuoto: torna la traduzione
    let r = call(
        &ctx,
        &c,
        "PUT",
        "/api/consent-kinds/regulation",
        Some(put("")),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let list = kinds(&ctx, &c).await;
    assert_eq!(find(&list, "regulation")["name"], Value::Null);
    assert_eq!(find(&list, "regulation")["required"], false);
}

#[laravel::test]
async fn codici_rifiutati(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let post = |code: &str, name: &str| json!({"code": code, "name": name, "required": false});
    let code_of = |r: crate::common::Resp, status: u16| {
        assert_eq!(r.status, status, "{}", r.body);
        r.body["error"]["code"].as_str().unwrap().to_owned()
    };

    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/consent-kinds",
        Some(post("privacy", "Privacy")),
    )
    .await;
    assert_eq!(code_of(r, 409), "consent_kind.code_taken");
    ok(call(&ctx, &c, "POST", "/api/consent-kinds", Some(giornali())).await);
    let r = call(&ctx, &c, "POST", "/api/consent-kinds", Some(giornali())).await;
    assert_eq!(code_of(r, 409), "consent_kind.code_taken");
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/consent-kinds",
        Some(post("Giornali Locali", "Giornali")),
    )
    .await;
    assert_eq!(code_of(r, 400), "consent_kind.invalid");
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/consent-kinds",
        Some(post("radio", "  ")),
    )
    .await;
    assert_eq!(code_of(r, 400), "consent_kind.invalid");
    let r = call(
        &ctx,
        &c,
        "PUT",
        "/api/consent-kinds/giornali",
        Some(json!({"name": "", "required": false, "archived": false})),
    )
    .await;
    assert_eq!(code_of(r, 400), "consent_kind.invalid");
}

#[laravel::test]
async fn tipi_separati_per_ente(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    ok(call(&ctx, &c, "POST", "/api/consent-kinds", Some(giornali())).await);
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let list = ok(send(
        &ctx.app,
        "GET",
        &ctx.b,
        "/api/consent-kinds",
        Some(&bruno),
        None,
    )
    .await);
    let codes: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k["code"].as_str().unwrap())
        .collect();
    assert_eq!(
        codes,
        [
            "privacy",
            "images",
            "regulation",
            "marketing",
            "code_of_conduct"
        ]
    );
}

#[laravel::test]
async fn audit_dei_tipi(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    ok(call(&ctx, &c, "POST", "/api/consent-kinds", Some(giornali())).await);
    let tenant = ctx.tenant(&ctx.a).await;
    let created: i64 = tenancy::run(tenant, async || {
        sql::query(
            "select count(*) from audit_log where action = 'create' and entity = 'consent_kind'",
        )
        .scalar_one()
        .await
    })
    .await
    .unwrap();
    assert_eq!(created, 1);
}

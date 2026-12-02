//! Template e modelli: la carta intestata è un template; un template ne estende un altro e un
//! modello estende un template, con il formato ereditato; niente giri di estensioni; i modelli con
//! la vecchia carta intestata fissa passano al template.

use crate::common::{Ctx, login, send, setup};
use axum::http::StatusCode;
use serde_json::{Value, json};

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
async fn template_estesi_e_formato_ereditato(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let post = |path: &'static str, body: Value| {
        let (ctx, c) = (&ctx, c.clone());
        async move { call(ctx, &c, "POST", path, Some(body)).await }
    };
    let list = call(&ctx, &c, "GET", "/api/document-templates", None).await;
    let base = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["code"] == "carta-intestata")
        .unwrap()
        .clone();
    assert_eq!(
        (base["kind"].as_str(), base["paper"].as_str()),
        (Some("layout"), Some("a4"))
    );
    let letter = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["code"] == "lettera")
        .unwrap()
        .clone();
    assert_eq!(letter["parent_code"], "carta-intestata");

    let layout = |html: &str| {
        json!({"code": "banda", "kind": "layout", "name": "Carta della banda",
        "parent_code": "carta-intestata", "html": html})
    };
    let bad = post("/api/document-templates", layout("<p>senza posto</p>")).await;
    assert_eq!(bad.body["error"]["code"], "template.invalid");
    let made = post(
        "/api/document-templates",
        layout("<div class=\"x\">{{ content }}</div><footer>Piè della banda</footer>"),
    )
    .await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.body);
    assert_eq!(
        made.body["paper"],
        Value::Null,
        "il formato viene dalla carta intestata"
    );

    // la carta intestata non può estendere chi la estende
    let ring = post(
        "/api/document-templates/carta-intestata/versions",
        json!({"name": "Carta intestata",
        "parent_code": "banda", "html": "{{ content }}"}),
    )
    .await;
    assert_eq!(ring.body["error"]["code"], "template.invalid");
    assert!(
        ring.body["error"]["detail"]
            .as_str()
            .unwrap()
            .contains("cerchio"),
        "{}",
        ring.body
    );

    let alone = post(
        "/api/document-templates",
        json!({"code": "avviso", "kind": "letter", "name": "Avviso",
        "html": "<p>x</p>"}),
    )
    .await;
    assert_eq!(
        alone.body["error"]["code"], "template.invalid",
        "senza template serve il formato"
    );
    let html = "<p>Avviso per {{ person.full_name }}</p>";
    let model = post(
        "/api/document-templates",
        json!({"code": "avviso", "kind": "letter", "name": "Avviso",
        "parent_code": "banda", "html": html}),
    )
    .await;
    assert_eq!(model.status, StatusCode::CREATED, "{}", model.body);

    let preview = post(
        "/api/document-templates/preview",
        json!({"kind": "letter", "parent_code": "banda",
        "html": html, "format": "html"}),
    )
    .await;
    let page = String::from_utf8_lossy(&preview.raw);
    assert!(
        page.contains("Avviso per Giulia Rossi")
            && page.contains("Piè della banda")
            && page.contains("C.F."),
        "{page}"
    );
    let inside = page.find("Avviso per").unwrap() > page.find("class=\"x\"").unwrap();
    assert!(inside, "il modello sta al posto di {{{{ content }}}}");
    let preview = post(
        "/api/document-templates/preview",
        json!({"kind": "layout", "code": "banda",
        "parent_code": "carta-intestata", "html": "<div>{{ content }}</div>", "format": "html"}),
    )
    .await;
    assert!(String::from_utf8_lossy(&preview.raw).contains("Qui va il contenuto"));

    // un modello con la vecchia carta intestata fissa passa al template, con la stessa pagina
    let old = post(
        "/api/document-templates",
        json!({"code": "vecchia", "kind": "letter", "name": "Vecchia",
        "paper": "a4", "html": "{{ letterhead }}<p>Testo</p>"}),
    )
    .await;
    assert_eq!(old.status, StatusCode::CREATED, "{}", old.body);
    let detail = call(&ctx, &c, "GET", "/api/document-templates/vecchia", None).await;
    let t = &detail.body["template"];
    assert_eq!(
        (t["version"].as_i64(), t["parent_code"].as_str()),
        (Some(2), Some("carta-intestata"))
    );
    assert!(!t["html"].as_str().unwrap().contains("letterhead"));

    // i segnaposto di prima in italiano passano all'inglese, con una versione nuova
    let fields = json!([{"key": "x", "label": "X", "kind": "text"}]);
    let old = post("/api/document-templates", json!({"code": "campi-vecchi", "kind": "letter", "name": "Campi",
        "paper": "a4", "html": "<p>{% if campi.x %}{{ campi.x }}{% endif %}</p>", "fields": fields})).await;
    assert_eq!(old.status, StatusCode::CREATED, "{}", old.body);
    let detail = call(
        &ctx,
        &c,
        "GET",
        "/api/document-templates/campi-vecchi",
        None,
    )
    .await;
    let t = &detail.body["template"];
    assert_eq!(t["version"], 2);
    assert_eq!(
        t["html"],
        "<p>{% if fields.x %}{{ fields.x }}{% endif %}</p>"
    );

    // a cosa serve: i predefiniti hanno la loro descrizione
    let base = call(
        &ctx,
        &c,
        "GET",
        "/api/document-templates/carta-intestata",
        None,
    )
    .await;
    assert!(
        base.body["template"]["description"]
            .as_str()
            .unwrap()
            .contains("intestazione")
    );
}

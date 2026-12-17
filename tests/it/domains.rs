//! Domini propri: verifica TXT, risoluzione dell'ente, domini di altri enti, controllo per i
//! certificati, passaggio fra domini dello stesso ente.

use crate::common::{Ctx, login, send, setup};
use axum::http::StatusCode;
use serde_json::{Value, json};

async fn post(
    ctx: &Ctx,
    slug: &str,
    path: &str,
    cookie: Option<&str>,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, "POST", slug, path, cookie, body).await
}

fn publish_txt(ctx: &Ctx, host: &str, value: &str) {
    ctx.dns
        .0
        .lock()
        .unwrap()
        .insert(format!("_verification.{host}"), vec![value.to_owned()]);
}

/// I test passano l'host come "slug" a `send`, che aggiunge ".localhost:5173".
#[laravel::test]
async fn dominio_verificato_porta_all_ente(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let host = format!("iscrizioni.{}", ctx.a); // → iscrizioni.<slug>.localhost
    let full = format!("{host}.localhost");

    let bad = post(
        &ctx,
        &ctx.a,
        "/api/domains",
        Some(&admin),
        Some(json!({ "host": format!("{}.localhost", ctx.b) })),
    )
    .await;
    assert_eq!(
        bad.body["error"]["code"], "domain.invalid",
        "un sottodominio della piattaforma non è un dominio proprio"
    );

    let added = post(
        &ctx,
        &ctx.a,
        "/api/domains",
        Some(&admin),
        Some(json!({ "host": full.to_uppercase() })),
    )
    .await;
    assert_eq!(added.status, StatusCode::CREATED, "{:?}", added.body);
    assert_eq!(added.body["status"], "pending");
    let token = added.body["verification_token"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(token.starts_with("civica-verification="), "{token}");

    // prima della verifica il dominio non porta a nessun ente
    let before = send(
        &ctx.app,
        "POST",
        &host,
        "/api/auth/login",
        None,
        Some(json!({ "email": "anna@example.org", "password": "password-di-a" })),
    )
    .await;
    assert_eq!(before.body["error"]["code"], "tenant.not_found");

    let failed = post(
        &ctx,
        &ctx.a,
        &format!("/api/domains/{full}/verification"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(failed.body["error"]["code"], "domain.verification_failed");
    publish_txt(&ctx, &full, &token);
    let ok = post(
        &ctx,
        &ctx.a,
        &format!("/api/domains/{full}/verification"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(
        (
            ok.status,
            ok.body["status"].as_str(),
            ok.body["is_primary"].as_bool()
        ),
        (StatusCode::OK, Some("active"), Some(true))
    );

    // ora il dominio è l'ente A, con le sue credenziali
    let on_domain = send(
        &ctx.app,
        "POST",
        &host,
        "/api/auth/login",
        None,
        Some(json!({ "email": "anna@example.org", "password": "password-di-a" })),
    )
    .await;
    assert_eq!(on_domain.status, StatusCode::NO_CONTENT);
    let on_domain_b = send(
        &ctx.app,
        "POST",
        &host,
        "/api/auth/login",
        None,
        Some(json!({ "email": "bruno@example.org", "password": "password-di-b" })),
    )
    .await;
    assert_eq!(on_domain_b.status, StatusCode::UNAUTHORIZED);

    // l'ente B non può prendersi un dominio attivo di A, né vederlo
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let taken = post(
        &ctx,
        &ctx.b,
        "/api/domains",
        Some(&bruno),
        Some(json!({ "host": full })),
    )
    .await;
    assert_eq!(taken.body["error"]["code"], "domain.taken");
    let list_b = send(&ctx.app, "GET", &ctx.b, "/api/domains", Some(&bruno), None).await;
    assert_eq!(list_b.body["items"], json!([]));
    let verify_b = post(
        &ctx,
        &ctx.b,
        &format!("/api/domains/{full}/verification"),
        Some(&bruno),
        None,
    )
    .await;
    assert_eq!(verify_b.status, StatusCode::NOT_FOUND);

    // controllo dei certificati per il proxy
    for (domain, expected) in [
        (full.clone(), StatusCode::OK),
        (format!("{}.localhost", ctx.a), StatusCode::OK),
        ("sconosciuto.esempio.it".to_owned(), StatusCode::NOT_FOUND),
    ] {
        let res = send(
            &ctx.app,
            "GET",
            "x",
            &format!("/api/tls-ask?domain={domain}"),
            None,
            None,
        )
        .await;
        assert_eq!(res.status, expected, "{domain}");
    }

    // tolto da A, B può prenderlo solo con una nuova verifica
    let removed = send(
        &ctx.app,
        "DELETE",
        &ctx.a,
        &format!("/api/domains/{full}"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    let retaken = post(
        &ctx,
        &ctx.b,
        "/api/domains",
        Some(&bruno),
        Some(json!({ "host": full })),
    )
    .await;
    assert_eq!(retaken.status, StatusCode::CREATED);
    assert_ne!(
        retaken.body["verification_token"].as_str(),
        Some(token.as_str())
    );
    let still_old_txt = post(
        &ctx,
        &ctx.b,
        &format!("/api/domains/{full}/verification"),
        Some(&bruno),
        None,
    )
    .await;
    assert_eq!(
        still_old_txt.body["error"]["code"], "domain.verification_failed",
        "il vecchio record TXT di A non basta"
    );
}

/// I record pubblicati con il nome di prima (`_verifica.<host>`) valgono ancora.
#[laravel::test]
async fn record_txt_col_nome_di_prima(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let full = format!("vecchio.{}.localhost", ctx.a);
    let added = post(
        &ctx,
        &ctx.a,
        "/api/domains",
        Some(&admin),
        Some(json!({ "host": full })),
    )
    .await;
    let token = added.body["verification_token"].as_str().unwrap();
    ctx.dns
        .0
        .lock()
        .unwrap()
        .insert(format!("_verifica.{full}"), vec![token.to_owned()]);
    let ok = post(
        &ctx,
        &ctx.a,
        &format!("/api/domains/{full}/verification"),
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(ok.body["status"], "active", "{:?}", ok.body);
}

#[laravel::test]
async fn passaggio_fra_domini_dello_stesso_ente(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let host = format!("prenota.{}", ctx.a);
    let full = format!("{host}.localhost");
    let token = post(
        &ctx,
        &ctx.a,
        "/api/domains",
        Some(&admin),
        Some(json!({ "host": full })),
    )
    .await
    .body["verification_token"]
        .as_str()
        .unwrap()
        .to_owned();
    publish_txt(&ctx, &full, &token);
    post(
        &ctx,
        &ctx.a,
        &format!("/api/domains/{full}/verification"),
        Some(&admin),
        None,
    )
    .await;

    // verso un dominio di un altro ente: niente token
    let other = post(
        &ctx,
        &ctx.a,
        "/api/auth/handoff",
        Some(&admin),
        Some(json!({ "host": format!("{}.localhost:5173", ctx.b) })),
    )
    .await;
    assert_eq!(other.status, StatusCode::NOT_FOUND);

    let handoff = post(
        &ctx,
        &ctx.a,
        "/api/auth/handoff",
        Some(&admin),
        Some(json!({ "host": format!("{full}:5173"), "next": "/persone?q=a b" })),
    )
    .await;
    assert_eq!(handoff.status, StatusCode::OK, "{:?}", handoff.body);
    let url = handoff.body["url"].as_str().unwrap().to_owned();
    assert!(
        url.starts_with(&format!(
            "http://{full}:5173/passaggio?next=/persone%3Fq%3Da%20b#token="
        )),
        "{url}"
    );
    let token = json!({ "token": url.split_once("#token=").unwrap().1 });

    // aprire un indirizzo col token non fa entrare: serve la conferma della pagina d'arrivo
    let get = send(
        &ctx.app,
        "GET",
        &host,
        &format!(
            "/api/auth/handoff?token={}",
            token["token"].as_str().unwrap()
        ),
        None,
        None,
    )
    .await;
    assert!(get.session_cookie.is_none(), "{:?}", get.status);

    // la pagina mostra con chi si entra, senza usare il token
    let check = post(
        &ctx,
        &host,
        "/api/auth/handoff/checks",
        None,
        Some(token.clone()),
    )
    .await;
    assert_eq!(check.body["email"], "anna@example.org", "{:?}", check.body);

    // il token non vale su un altro ente
    let wrong = post(
        &ctx,
        &ctx.b,
        "/api/auth/handoff/redemption",
        None,
        Some(token.clone()),
    )
    .await;
    assert_eq!(wrong.body["error"]["code"], "auth.token_invalid");

    let redeem = post(
        &ctx,
        &host,
        "/api/auth/handoff/redemption",
        None,
        Some(token.clone()),
    )
    .await;
    assert_eq!(redeem.status, StatusCode::NO_CONTENT, "{:?}", redeem.body);
    let cookie = redeem
        .session_cookie
        .expect("sessione sul dominio di arrivo");
    let me = send(&ctx.app, "GET", &host, "/api/me", Some(&cookie), None).await;
    assert_eq!(me.body["email"], "anna@example.org");

    let again = post(
        &ctx,
        &host,
        "/api/auth/handoff/redemption",
        None,
        Some(token.clone()),
    )
    .await;
    assert_eq!(
        again.body["error"]["code"], "auth.token_invalid",
        "il token vale una volta"
    );
    let check = post(&ctx, &host, "/api/auth/handoff/checks", None, Some(token)).await;
    assert_eq!(check.body["error"]["code"], "auth.token_invalid");
}

/// Sui domini propri il back-office è spento finché l'ente non lo consente; la pagina d'arrivo
/// sa dove aprirlo.
#[laravel::test]
async fn back_office_solo_dove_consentito(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let host = format!("soci.{}", ctx.a);
    let full = format!("{host}.localhost");
    let token = post(
        &ctx,
        &ctx.a,
        "/api/domains",
        Some(&admin),
        Some(json!({ "host": full })),
    )
    .await
    .body["verification_token"]
        .as_str()
        .unwrap()
        .to_owned();
    publish_txt(&ctx, &full, &token);
    post(
        &ctx,
        &ctx.a,
        &format!("/api/domains/{full}/verification"),
        Some(&admin),
        None,
    )
    .await;

    let site = send(&ctx.app, "GET", &host, "/api/site", None, None).await;
    assert_eq!(site.body["backoffice"], false);
    assert_eq!(site.body["backoffice_host"], format!("{}.localhost", ctx.a));
    let main = send(&ctx.app, "GET", &ctx.a, "/api/site", None, None).await;
    assert_eq!(main.body["backoffice"], true);

    let cookie = login(&ctx.app, &host, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let me = send(&ctx.app, "GET", &host, "/api/me", Some(&cookie), None).await;
    assert_eq!(
        me.status,
        StatusCode::OK,
        "l'area personale resta raggiungibile"
    );
    let persons = send(&ctx.app, "GET", &host, "/api/persons", Some(&cookie), None).await;
    assert_eq!(
        (persons.status, persons.body["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("auth.backoffice_elsewhere"))
    );

    let updated = send(
        &ctx.app,
        "PATCH",
        &ctx.a,
        &format!("/api/domains/{full}"),
        Some(&admin),
        Some(json!({ "allow_backoffice": true })),
    )
    .await;
    assert_eq!(updated.body["allow_backoffice"], true);
    let persons = send(&ctx.app, "GET", &host, "/api/persons", Some(&cookie), None).await;
    assert_eq!(persons.status, StatusCode::OK);

    // un altro ente non tocca i domini di A
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let other = send(
        &ctx.app,
        "PATCH",
        &ctx.b,
        &format!("/api/domains/{full}"),
        Some(&bruno),
        Some(json!({ "allow_backoffice": false })),
    )
    .await;
    assert_eq!(other.status, StatusCode::NOT_FOUND);
}

/// Widget configurabili: tipo, oggetto (un evento o uno spazio aperto a tutti), colori leggibili;
/// la pagina pubblica legge il widget dal codice, col colore del testo sui pulsanti.
#[laravel::test]
async fn widget_con_stile(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let call = |method: &'static str, path: String, body: Option<Value>| {
        let (app, slug, c) = (ctx.app.clone(), ctx.a.clone(), c.clone());
        async move { send(&app, method, &slug, &path, Some(&c), body).await }
    };
    let style = json!({"primary": "#0b5394", "background": "#ffffff", "radius": "large", "font": "serif", "title": true});
    let r = call(
        "POST",
        "/api/widgets".into(),
        Some(json!({"code": "concerti", "name": "Concerti",
        "kind": "spaces", "target": "nessuno", "style": style})),
    )
    .await;
    assert_eq!(
        (r.body["error"]["code"].as_str(), r.status),
        (Some("widget.invalid"), StatusCode::BAD_REQUEST),
        "lo spazio non esiste"
    );
    let r = call(
        "POST",
        "/api/widgets".into(),
        Some(json!({"code": "pallido", "name": "Pallido",
        "kind": "spaces", "style": {"primary": "#fafafa", "background": "#ffffff"}})),
    )
    .await;
    assert_eq!(
        r.body["error"]["detail"],
        "i pulsanti non si distinguono dallo sfondo"
    );
    let made = call(
        "POST",
        "/api/widgets".into(),
        Some(json!({"code": "eventi", "name": "Tutti gli eventi",
        "kind": "spaces", "target": "#eventi", "style": style})),
    )
    .await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.body);
    let again = call(
        "POST",
        "/api/widgets".into(),
        Some(json!({"code": "eventi", "name": "Doppio", "kind": "activities"})),
    )
    .await;
    assert_eq!(again.body["error"]["detail"], "codice già usato");

    let public = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/public/widgets/eventi",
        None,
        None,
    )
    .await;
    assert_eq!(
        (
            public.body["kind"].as_str(),
            public.body["style"]["radius"].as_str(),
            public.body["text_on_primary"].as_str()
        ),
        (Some("spaces"), Some("large"), Some("#ffffff")),
        "{}",
        public.body
    );
    let id = made.body["id"].as_str().unwrap();
    let mut changed = made.body.clone();
    changed["style"]["primary"] = json!("#ffd966");
    changed["style"]["background"] = json!("#1f1d1a");
    let r = call("PUT", format!("/api/widgets/{id}"), Some(changed)).await;
    assert_eq!(
        r.body["text_on_primary"], "#1f1d1a",
        "sul giallo si scrive scuro"
    );
    let yaml = String::from_utf8(call("GET", "/api/config/export".into(), None).await.raw).unwrap();
    assert!(
        yaml.contains("widgets:") && yaml.contains("code: eventi"),
        "il widget viaggia con la configurazione"
    );
    assert_eq!(
        call("DELETE", format!("/api/widgets/{id}"), None)
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        send(
            &ctx.app,
            "GET",
            &ctx.a,
            "/api/public/widgets/eventi",
            None,
            None
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
}

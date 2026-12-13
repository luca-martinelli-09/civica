//! Accesso con un fornitore esterno (qui quello finto di sviluppo): dal dominio dell'ente al
//! fornitore, ritorno sull'indirizzo della piattaforma, passaggio al dominio dell'ente.

use crate::common::{Ctx, send, setup};
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use tower::ServiceExt;

/// Risposta di un GET/POST senza seguire i reindirizzamenti: stato e `Location`.
async fn hop(ctx: &Ctx, req: Request<Body>) -> (StatusCode, String) {
    let res = ctx.app.clone().oneshot(req).await.unwrap();
    let location = res
        .headers()
        .get(header::LOCATION)
        .map(|l| l.to_str().unwrap().to_owned())
        .unwrap_or_default();
    (res.status(), location)
}

fn param(url: &str, key: &str) -> String {
    url.split(['?', '&'])
        .find_map(|kv| kv.strip_prefix(&format!("{key}=")))
        .map(|v| v.replace("%3A", ":").replace("%2F", "/"))
        .unwrap_or_default()
}

fn path(url: &str) -> String {
    url[url.find("/api/").expect("percorso API")..].to_owned()
}

/// Dal pulsante dell'ente al ritorno dal fornitore: restituisce dove porta il ritorno.
async fn sign_in(ctx: &Ctx, slug: &str, email: &str) -> (String, String) {
    let (status, authorize) = hop(
        ctx,
        Request::get("/api/auth/sso/dev/start?next=/persone")
            .header(header::HOST, format!("{slug}.localhost"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER);
    assert!(
        authorize.starts_with("http://accesso.localhost/api/sso/dev/authorize?"),
        "{authorize}"
    );
    assert!(authorize.contains("code_challenge_method=S256"));
    let form = format!(
        "email={email}&state={}&nonce={}&redirect_uri={}",
        param(&authorize, "state"),
        param(&authorize, "nonce"),
        "http%3A%2F%2Faccesso.localhost%2Fapi%2Fsso%2Fcallback"
    );
    let (status, callback) = hop(
        ctx,
        Request::post("/api/sso/dev/authorize")
            .header(header::HOST, "accesso.localhost")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(form))
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{callback}");
    let (_, target) = hop(
        ctx,
        Request::get(path(&callback))
            .header(header::HOST, "accesso.localhost")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    (callback, target)
}

#[laravel::test]
async fn accesso_con_fornitore_esterno(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (callback, target) = sign_in(&ctx, &ctx.a, "anna%40example.org").await;
    assert!(
        target.starts_with(&format!(
            "http://{}.localhost/passaggio?next=/persone#token=",
            ctx.a
        )),
        "{target}"
    );
    let token = target.split_once("#token=").unwrap().1;
    let res = ctx
        .app
        .clone()
        .oneshot(
            Request::post("/api/auth/handoff/redemption")
                .header(header::HOST, format!("{}.localhost", ctx.a))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "token": token }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    let cookie = res
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with("sid="))
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned();
    let me = send(&ctx.app, "GET", &ctx.a, "/api/me", Some(&cookie), None).await;
    assert_eq!(me.body["email"], "anna@example.org");

    // lo stesso ritorno una seconda volta non vale
    let (_, again) = hop(
        &ctx,
        Request::get(path(&callback))
            .header(header::HOST, "accesso.localhost")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert!(again.is_empty() || !again.contains("token="), "{again}");

    // un'email senza account nell'ente torna alla pagina di accesso con l'errore
    let (_, target) = sign_in(&ctx, &ctx.a, "nessuno%40example.org").await;
    assert_eq!(
        target,
        format!("http://{}.localhost/login?sso=sso.no_account", ctx.a)
    );
    // l'identità collegata nell'ente A non apre l'ente B, dove quell'email non ha account
    let (_, target) = sign_in(&ctx, &ctx.b, "anna%40example.org").await;
    assert!(target.ends_with("/login?sso=sso.no_account"), "{target}");

    // fornitore non attivo
    let (status, _) = hop(
        &ctx,
        Request::get("/api/auth/sso/google/start")
            .header(header::HOST, format!("{}.localhost", ctx.a))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let providers = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/auth/sso/providers",
        None,
        None,
    )
    .await;
    assert_eq!(providers.body[0]["id"], "dev");
}

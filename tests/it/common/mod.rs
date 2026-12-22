//! Strumenti comuni dei test dell'API: due enti nuovi a ogni test e richieste HTTP in memoria,
//! attraverso l'applicazione Laravel del test (`#[laravel::test]`, middleware e rotte veri).
//! Richiede DATABASE_URL (app_user) e OWNER_DATABASE_URL (app_owner) nell'ambiente, da
//! `.env.testing` (vedi .env.example).
#![allow(dead_code)] // ogni file di test ne usa una parte

use app::{AppState, seed};
use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt;
use laravel::Application;
use laravel::testing::MakesConsoleRequests;
use laravel::testing::MakesHttpRequests;
use serde_json::{Value, json};
use std::sync::Arc;

use app::dns::StaticDns;
use sqlx::PgPool;
use tower::ServiceExt;

pub struct Ctx {
    pub app: Router,
    /// Record TXT finti per la verifica dei domini.
    pub dns: Arc<StaticDns>,
    pub owner: PgPool,
    pub pool: PgPool,
    pub a: String,
    pub b: String,
}

pub fn env(name: &str) -> String {
    std::env::var(name)
        .unwrap_or_else(|_| panic!("{name} mancante: caricare .env (vedi .env.example)"))
}

/// Le migrazioni di Laravel (`migrate`), una volta sola per tutti i test del processo.
pub async fn migrate(app: &Application) {
    static DONE: tokio::sync::OnceCell<()> = tokio::sync::OnceCell::const_new();
    DONE.get_or_init(|| async {
        app.command("migrate --force --database owner")
            .await
            .assert_successful();
    })
    .await;
}

/// Due enti nuovi a ogni test, con nomi casuali: i test non si pestano i piedi.
pub async fn setup(app: &Application) -> Ctx {
    setup_with(app, false).await
}

/// Come `setup`; con `secure` l'API si comporta come in produzione (https, cookie Secure).
pub async fn setup_with(app: &Application, secure: bool) -> Ctx {
    migrate(app).await;
    let owner = PgPool::connect(&env("OWNER_DATABASE_URL")).await.unwrap();
    let suffix = format!("{:012x}", rand::random::<u64>() >> 16);
    let (a, b) = (format!("test-a-{suffix}"), format!("test-b-{suffix}"));
    seed::tenant_with_account(&a, "anna@example.org", "password-di-a")
        .await
        .unwrap();
    seed::tenant_with_account(&b, "bruno@example.org", "password-di-b")
        .await
        .unwrap();
    // la verifica in due passaggi obbligatoria ha i suoi test (due_passaggi.rs): qui è spenta
    sqlx::query("update platform.tenant set require_staff_2fa = false where slug in ($1, $2)")
        .bind(&a)
        .bind(&b)
        .execute(&owner)
        .await
        .unwrap();
    let pool = PgPool::connect(&env("DATABASE_URL")).await.unwrap();
    let dns = Arc::new(StaticDns::default());
    let state = AppState {
        base_domain: "localhost".into(),
        secure_cookies: secure,
        master_key: app::crypto::MasterKey::from_env().expect("MASTER_KEY nell'ambiente dei test"),
        dns: dns.clone(),
        cname_target: Some("domini.localhost".into()),
        pdf_service: std::env::var("PDF_SERVICE_URL").ok().map(Into::into),
        sso: Arc::new(app::actions::sso::Sso {
            providers: vec![app::actions::sso::Sso::dev_provider(
                "http://accesso.localhost",
            )],
            callback_base: Some("http://accesso.localhost".into()),
            exchange: Arc::new(app::actions::sso::HttpExchange),
        }),
        fake_payments: true,
        stripe_api_base: Some(fake_stripe().await.into()),
        paypal_api_base: Some(fake_paypal().await.into()),
        email_webhook_secret: Some("segreto-di-prova".into()),
        // i webhook dei test vanno a un server in locale
        webhook_allow_private: true,
        operator_two_factor: true,
        telegram_bot_token: Some("1:bot-della-piattaforma".into()),
        telegram_api_base: Some(fake_telegram().await.into()),
        google_wallet: Some(std::sync::Arc::new(test_wallet_issuer())),
        google_wallet_api_base: Some(fake_google_wallet().await.into()),
    };
    // lo stato dell'API di questo test al posto di quello dell'ambiente
    app.swap(state);
    Ctx {
        // con X-Forwarded-For la richiesta arriva dal proxy fidato dei test (127.0.0.1,
        // TRUST_PROXY): senza connessione Laravel toglierebbe l'intestazione. Le altre non hanno
        // un IP, come le richieste costruite a mano, e non contano nei limiti per indirizzo
        app: app
            .clone()
            .into_router()
            .layer(tower::util::MapRequestLayer::new(
                |mut req: axum::extract::Request| {
                    if req.headers().contains_key("x-forwarded-for") {
                        req.extensions_mut().insert(axum::extract::ConnectInfo(
                            std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
                        ));
                    }
                    req
                },
            )),
        dns,
        owner,
        pool,
        a,
        b,
    }
}

pub struct Resp {
    pub status: StatusCode,
    pub session_cookie: Option<String>,
    pub body: Value,
    /// Corpo così com'è, per le risposte che non sono JSON (HTML, PDF).
    pub raw: Vec<u8>,
}

pub async fn send(
    app: &Router,
    method: &str,
    slug: &str,
    path: &str,
    cookie: Option<&str>,
    body: Option<Value>,
) -> Resp {
    let mut req = Request::builder()
        .method(Method::from_bytes(method.as_bytes()).unwrap())
        .uri(path)
        .header(header::HOST, format!("{slug}.localhost:5173"));
    if let Some(cookie) = cookie {
        req = req.header(header::COOKIE, cookie);
    }
    let req = match body {
        Some(body) => req
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())),
        None => req.body(Body::empty()),
    }
    .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let session_cookie = res
        .headers()
        .get_all(header::SET_COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .find(|v| v.starts_with("sid=") && !v.starts_with("sid=;"))
        .map(|v| v.split(';').next().unwrap().to_owned());
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    Resp {
        status,
        session_cookie,
        body,
        raw: bytes.to_vec(),
    }
}

/// Come `send`, con un file come corpo (import).
pub async fn send_raw(
    app: &Router,
    method: &str,
    slug: &str,
    path: &str,
    cookie: Option<&str>,
    bytes: Vec<u8>,
) -> Resp {
    let mut req = Request::builder()
        .method(Method::from_bytes(method.as_bytes()).unwrap())
        .uri(path)
        .header(header::HOST, format!("{slug}.localhost:5173"))
        .header(header::CONTENT_TYPE, "application/octet-stream");
    if let Some(cookie) = cookie {
        req = req.header(header::COOKIE, cookie);
    }
    let res = app
        .clone()
        .oneshot(req.body(Body::from(bytes)).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    Resp {
        status,
        session_cookie: None,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        raw: bytes.to_vec(),
    }
}

/// L'host di un ente, per le richieste del client di test di Laravel.
pub fn host(slug: &str) -> String {
    format!("{slug}.localhost:5173")
}

impl Ctx {
    /// L'id dell'ente dal suo slug.
    pub async fn tenant(&self, slug: &str) -> uuid::Uuid {
        sqlx::query_scalar("select id from platform.tenant where slug = $1")
            .bind(slug)
            .fetch_one(&self.owner)
            .await
            .unwrap()
    }
}

/// Il cookie `sid` dopo l'accesso, per le richieste del client di test di Laravel
/// (`.cookie("sid", &sid)`).
pub async fn session(app: &Application, slug: &str, email: &str, password: &str) -> String {
    app.post("/api/auth/login")
        .header("host", host(slug))
        // il client di test arriva da 127.0.0.1, il proxy dei test: un client a caso dietro di
        // lui, così gli accessi di tutta la suite non si sommano nel limite per indirizzo
        .header(
            "x-forwarded-for",
            format!("198.18.{}.{}", rand::random::<u8>(), rand::random::<u8>()),
        )
        .json(json!({ "email": email, "password": password }))
        .await
        .assert_no_content()
        .cookie("sid")
        .expect("cookie di sessione dopo l'accesso")
}

pub async fn login(app: &Router, slug: &str, email: &str, password: &str) -> Resp {
    send(
        app,
        "POST",
        slug,
        "/api/auth/login",
        None,
        Some(json!({ "email": email, "password": password })),
    )
    .await
}

/// Un finto Stripe in locale: accetta la chiave `rk_test_buona`; una sessione nasce aperta, si paga
/// con `POST /paga/{id}` e la commissione è di 87 centesimi.
pub async fn fake_stripe() -> String {
    use axum::extract::{Path, State};
    use axum::http::{HeaderMap, StatusCode};
    use axum::response::{IntoResponse, Response};
    use axum::routing::{get, post};
    use base64::Engine as _;
    use serde_json::{Value, json};
    type Sessions = Arc<std::sync::Mutex<std::collections::HashMap<String, Value>>>;
    fn known(headers: &HeaderMap) -> bool {
        let good = base64::engine::general_purpose::STANDARD.encode("rk_test_buona:");
        headers.get("authorization").and_then(|h| h.to_str().ok()) == Some(&format!("Basic {good}"))
    }
    fn refused() -> Response {
        let body = json!({"error": {"message": "Invalid API Key provided"}});
        (StatusCode::UNAUTHORIZED, axum::Json(body)).into_response()
    }
    fn change(s: &Sessions, id: &str, to: Value) -> Response {
        match s.lock().unwrap().get_mut(id) {
            Some(session) => {
                for (k, v) in to.as_object().unwrap() {
                    session[k] = v.clone();
                }
                axum::Json(session.clone()).into_response()
            }
            None => StatusCode::NOT_FOUND.into_response(),
        }
    }
    let app = axum::Router::new()
        .route(
            "/checkout/sessions",
            post(|State(s): State<Sessions>, headers: HeaderMap, body: String| async move {
                if !known(&headers) {
                    return refused();
                }
                let id = format!("cs_{}", uuid::Uuid::new_v4().simple());
                let session = json!({"id": id, "status": "open", "payment_status": "unpaid",
                    "url": format!("https://stripe.test/{id}"), "richiesta": body});
                s.lock().unwrap().insert(id, session.clone());
                axum::Json(session).into_response()
            }),
        )
        .route(
            "/checkout/sessions/{id}",
            get(|State(s): State<Sessions>, headers: HeaderMap, Path(id): Path<String>| async move {
                if known(&headers) { change(&s, &id, json!({})) } else { refused() }
            }),
        )
        .route(
            "/checkout/sessions/{id}/expire",
            post(|State(s): State<Sessions>, Path(id): Path<String>| async move {
                change(&s, &id, json!({"status": "expired"}))
            }),
        )
        .route(
            "/paga/{id}",
            post(|State(s): State<Sessions>, Path(id): Path<String>| async move {
                let paid = json!({"status": "complete", "payment_status": "paid", "payment_intent": "pi_1"});
                change(&s, &id, paid)
            }),
        )
        .route(
            "/payment_intents/{id}",
            get(|| async {
                axum::Json(json!({"latest_charge": {"balance_transaction": {"fee": 87}}}))
            }),
        )
        .with_state(Sessions::default());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{address}")
}

/// Porta un account invitato allo stato attivo con la password data, al posto del link dell'email.
pub async fn activate(tenant: uuid::Uuid, account: uuid::Uuid, password: &str) {
    let hash = app::auth::hash_password(password).await.unwrap();
    app::tenancy::run(tenant, async || {
        app::models::Account::query()
            .filter(app::models::Account::id.eq(account))
            .update_values(laravel::db::values! { password_hash: hash.as_str(), status: "active" })
            .await
    })
    .await
    .unwrap();
}

/// Invia i messaggi in coda di un ente, come il job `SendMessage` (i job dei test restano nella
/// tabella `jobs`, condivisa coi test in parallelo: qui solo quelli dell'ente).
pub async fn send_queued(tenant: uuid::Uuid) {
    let queued: Vec<uuid::Uuid> = app::tenancy::run(tenant, async || {
        app::models::Message::query()
            .filter(app::models::Message::status.eq("queued"))
            .order_by(app::models::Message::queued_at)
            .get()
            .await
            .map(|m| m.into_iter().map(|m| m.id).collect())
    })
    .await
    .unwrap();
    for id in queued {
        app::delivery::send_message(tenant, id).await.unwrap();
    }
}

/// Il cookie di sessione (se la risposta ne ha uno) non dà accesso: la sessione di Laravel parte
/// anche per chi non è entrato, ma senza account.
pub async fn assert_guest(ctx: &Ctx, slug: &str, cookie: Option<&str>) {
    let me = send(&ctx.app, "GET", slug, "/api/me", cookie, None).await;
    assert_eq!(me.status, StatusCode::UNAUTHORIZED, "{}", me.body);
}

/// L'entità giuridica a cui appartiene una sezione.
pub async fn section_entity(tenant: uuid::Uuid, section: &str) -> uuid::Uuid {
    let section = section.parse::<uuid::Uuid>().unwrap();
    app::tenancy::run(tenant, async || {
        Ok::<_, laravel::Error>(
            app::models::Section::find_or_fail(section)
                .await?
                .legal_entity_id,
        )
    })
    .await
    .unwrap()
}

/// Un finto PayPal in locale: accetta il secret `secret-buono`; ogni ordine nasce già approvato da
/// chi paga e resta tale finché non lo si incassa (commissione 87 centesimi).
pub async fn fake_paypal() -> String {
    use axum::extract::{Path, State};
    use axum::http::{HeaderMap, StatusCode};
    use axum::response::IntoResponse;
    use axum::routing::{get, post};
    use base64::Engine as _;
    use serde_json::{Value, json};
    type Orders = Arc<std::sync::Mutex<std::collections::HashMap<String, Value>>>;
    let orders = Orders::default();
    let app = axum::Router::new()
        .route(
            "/v1/oauth2/token",
            post(|headers: HeaderMap| async move {
                let good = base64::engine::general_purpose::STANDARD.encode("client-di-prova:secret-buono");
                match headers.get("authorization").and_then(|h| h.to_str().ok()) {
                    Some(h) if h == format!("Basic {good}") => {
                        axum::Json(json!({"access_token": "token-di-prova"})).into_response()
                    }
                    _ => StatusCode::UNAUTHORIZED.into_response(),
                }
            }),
        )
        .route(
            "/v2/checkout/orders",
            post(|State(o): State<Orders>, axum::Json(body): axum::Json<Value>| async move {
                let id = format!("PP{}", uuid::Uuid::new_v4().simple());
                let order = json!({"id": id, "status": "APPROVED", "richiesta": body,
                    "links": [{"rel": "payer-action", "href": format!("https://paypal.test/{id}")}]});
                o.lock().unwrap().insert(id, order.clone());
                axum::Json(order)
            }),
        )
        .route(
            "/v2/checkout/orders/{id}",
            get(|State(o): State<Orders>, Path(id): Path<String>| async move {
                match o.lock().unwrap().get(&id) {
                    Some(order) => axum::Json(order.clone()).into_response(),
                    None => StatusCode::NOT_FOUND.into_response(),
                }
            }),
        )
        .route(
            "/v2/checkout/orders/{id}/capture",
            post(|State(o): State<Orders>, Path(id): Path<String>| async move {
                let mut all = o.lock().unwrap();
                let Some(order) = all.get_mut(&id).filter(|o| o["status"] == "APPROVED") else {
                    return StatusCode::UNPROCESSABLE_ENTITY.into_response();
                };
                order["status"] = json!("COMPLETED");
                order["purchase_units"] = json!([{"payments": {"captures": [{"status": "COMPLETED",
                    "seller_receivable_breakdown": {"paypal_fee": {"value": "0.87"}}}]}}]);
                axum::Json(order.clone()).into_response()
            }),
        )
        .with_state(orders);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{address}")
}

/// I messaggi ricevuti dal finto Telegram: il token del bot e il corpo di `sendMessage`.
pub static TELEGRAM_SENT: std::sync::LazyLock<std::sync::Mutex<Vec<(String, Value)>>> =
    std::sync::LazyLock::new(Default::default);

/// Un finto Telegram in locale: ogni token va bene tranne quelli con `sbagliato`; il bot si chiama
/// `bot_<numero del token>`.
pub async fn fake_telegram() -> String {
    use axum::extract::Path;
    use axum::http::StatusCode;
    use axum::response::IntoResponse;
    use axum::routing::{get, post};
    let app = axum::Router::new()
        .route(
            "/{bot}/getMe",
            get(|Path(bot): Path<String>| async move {
                let token = bot.trim_start_matches("bot");
                if token.contains("sbagliato") {
                    return (
                        StatusCode::UNAUTHORIZED,
                        axum::Json(json!({"ok": false, "description": "Unauthorized"})),
                    )
                        .into_response();
                }
                let id = token.split(':').next().unwrap_or_default();
                axum::Json(json!({"ok": true, "result": {"username": format!("bot_{id}")}}))
                    .into_response()
            }),
        )
        .route(
            "/{bot}/getChat",
            post(|axum::Json(body):axum::Json<Value>| async move {
                let id = body["chat_id"].as_str().unwrap().parse::<i64>().unwrap();
                axum::Json(json!({"ok":true,"result":{"id":id,"type":if id==99 {"group"} else {"private"}}}))
            }),
        )
        .route(
            "/{bot}/sendMessage",
            post(
                |Path(bot): Path<String>, axum::Json(body): axum::Json<Value>| async move {
                    let token = bot.trim_start_matches("bot").to_owned();
                    let mut sent = TELEGRAM_SENT.lock().unwrap();
                    sent.push((token, body));
                    axum::Json(json!({"ok": true, "result": {"message_id": sent.len()}}))
                },
            ),
        );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{address}")
}

/// L'emittente Google Wallet dei test, con una chiave RSA fatta apposta (non vale da nessuna parte).
pub fn test_wallet_issuer() -> app::actions::google_wallet::Issuer {
    let key = include_str!("../fixtures/wallet-test-key.pem");
    let json = json!({ "client_email": "wallet@test.iam.gserviceaccount.com", "private_key": key });
    app::actions::google_wallet::Issuer::parse("3388000000000000001", &json.to_string()).unwrap()
}

/// Le chiamate ricevute dal finto Google Wallet: metodo e percorso.
pub static WALLET_CALLS: std::sync::LazyLock<std::sync::Mutex<Vec<String>>> =
    std::sync::LazyLock::new(Default::default);

/// Un finto Google Wallet in locale: dà un token, conosce le classi già create (dopo la prima
/// `POST`) e nessun oggetto.
pub async fn fake_google_wallet() -> String {
    use axum::http::{Method, StatusCode, Uri};
    use axum::response::IntoResponse;
    let app = axum::Router::new().fallback(|method: Method, uri: Uri| async move {
        let path = uri.path().to_owned();
        WALLET_CALLS
            .lock()
            .unwrap()
            .push(format!("{method} {path}"));
        if path == "/token" {
            return axum::Json(json!({"access_token": "token-di-prova"})).into_response();
        }
        let known_class = method == Method::PUT
            && path.contains("/genericClass/")
            && WALLET_CALLS
                .lock()
                .unwrap()
                .iter()
                .any(|c| c.starts_with("POST") && c.ends_with("/genericClass"));
        if method == Method::PUT && !known_class {
            return StatusCode::NOT_FOUND.into_response();
        }
        axum::Json(json!({})).into_response()
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{address}")
}

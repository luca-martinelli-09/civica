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
        stripe: Some(Arc::new(app::actions::stripe::StripeConfig {
            secret_key: "sk_test_finta".into(),
            webhook_secret: "whsec_test".into(),
            api_base: fake_stripe().await,
        })),
        paypal_api_base: Some(fake_paypal().await.into()),
        email_webhook_secret: Some("segreto-di-prova".into()),
        // i webhook dei test vanno a un server in locale
        webhook_allow_private: true,
        operator_two_factor: true,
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

/// Un finto Stripe in locale, solo per le richieste di un account collegato: la Payment Intent
/// risponde con la commissione della sua transazione di saldo (87 centesimi), la sessione con uno
/// stato che dipende dal nome (`cs_paid…` pagata, `cs_expired…` scaduta, `cs_missing…`
/// sconosciuta, le altre aperte).
pub async fn fake_stripe() -> String {
    use axum::extract::Path;
    use axum::http::HeaderMap;
    use axum::response::IntoResponse;
    use axum::routing::get;
    let app = axum::Router::new()
        .route(
            "/checkout/sessions/{id}",
            get(|headers: HeaderMap, Path(id): Path<String>| async move {
                if headers.get("stripe-account").is_none() || id.starts_with("cs_missing") {
                    return axum::http::StatusCode::NOT_FOUND.into_response();
                }
                let (payment, status) = match id.as_str() {
                    i if i.starts_with("cs_paid") => ("paid", "complete"),
                    i if i.starts_with("cs_expired") => ("unpaid", "expired"),
                    _ => ("unpaid", "open"),
                };
                axum::Json(
                    serde_json::json!({"id": id, "payment_status": payment, "status": status,
                                              "payment_intent": "pi_finta"}),
                )
                .into_response()
            }),
        )
        .route(
            "/payment_intents/{id}",
            get(|headers: HeaderMap| async move {
                match headers.get("stripe-account") {
                    Some(_) => axum::Json(serde_json::json!({
                        "latest_charge": {"balance_transaction": {"fee": 87}}
                    }))
                    .into_response(),
                    None => axum::http::StatusCode::BAD_REQUEST.into_response(),
                }
            }),
        );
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

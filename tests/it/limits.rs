//! Protezioni comuni: intestazioni di sicurezza su ogni risposta e limiti di frequenza per
//! indirizzo IP sui moduli pubblici, che non toccano gli altri indirizzi.

use crate::common::setup;
use axum::body::Body;
use axum::http::{Request, StatusCode, header};
use serde_json::json;
use tower::ServiceExt;

async fn reset_from(ctx: &crate::common::Ctx, ip: &str) -> StatusCode {
    // i test girano dietro un proxy fidato: l'indirizzo è l'ultimo di X-Forwarded-For
    let req = Request::post("/api/auth/password-reset")
        .header(header::HOST, format!("{}.localhost:5173", ctx.a))
        .header("x-forwarded-for", ip)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(
            json!({"email": "nessuno@example.org"}).to_string(),
        ))
        .unwrap();
    ctx.app.clone().oneshot(req).await.unwrap().status()
}

#[laravel::test]
async fn moduli_pubblici_limitati_per_indirizzo(app: laravel::Application) {
    let ctx = setup(&app).await;
    // un indirizzo a caso per ogni esecuzione: i contatori durano dieci minuti
    let ip = format!("198.51.100.{}", rand::random::<u8>());
    for _ in 0..10 {
        assert_eq!(reset_from(&ctx, &ip).await, StatusCode::NO_CONTENT);
    }
    assert_eq!(reset_from(&ctx, &ip).await, StatusCode::TOO_MANY_REQUESTS);
    let other = format!("203.0.113.{}", rand::random::<u8>());
    assert_eq!(
        reset_from(&ctx, &other).await,
        StatusCode::NO_CONTENT,
        "un altro indirizzo passa"
    );
}

#[laravel::test]
async fn intestazioni_di_sicurezza(app: laravel::Application) {
    let ctx = setup(&app).await;
    let req = Request::get("/api/site")
        .header(header::HOST, format!("{}.localhost:5173", ctx.a))
        .body(Body::empty())
        .unwrap();
    let res = ctx.app.clone().oneshot(req).await.unwrap();
    let h = res.headers();
    assert_eq!(h["x-content-type-options"], "nosniff");
    assert_eq!(h["x-frame-options"], "SAMEORIGIN");
    assert_eq!(h["referrer-policy"], "strict-origin-when-cross-origin");
    assert_eq!(h["cache-control"], "no-store");
}

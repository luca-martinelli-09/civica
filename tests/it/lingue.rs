//! Lingue: un ente che sceglie il tedesco manda le email in tedesco; un account che sceglie
//! un'altra lingua riceve le sue in quella.

use crate::common::{Ctx, login, send, setup};
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};
use uuid::Uuid;

/// Lingua dell'ultima email di recupero della password di anna, il suo oggetto e lo stesso
/// oggetto in italiano.
async fn reset_mail(ctx: &Ctx) -> (String, String, String) {
    let r = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/auth/password-reset",
        None,
        Some(json!({"email": "anna@example.org"})),
    )
    .await;
    assert_eq!(r.status, 204);
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    let (locale, subject, italian) = tenancy::run(tenant, async || {
        let (template, locale, payload): (String, String, Value) = sql::query(
            "select template, locale, payload from message where recipient = 'anna@example.org' order by queued_at desc limit 1",
        )
        .one().await?;
        let subject = app::messages::render(&template, &locale, &payload).0;
        let italian = app::messages::render(&template, "it", &payload).0;
        Ok::<_, laravel::Error>((locale, subject, italian))
    })
    .await
    .unwrap();
    (locale, subject, italian)
}

#[laravel::test]
async fn un_ente_in_tedesco_scrive_in_tedesco(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let put = |path: &'static str, body: Value| {
        let (ctx, c) = (&ctx, c.clone());
        async move { send(&ctx.app, "PUT", &ctx.a, path, Some(&c), Some(body)).await }
    };
    assert_eq!(
        put("/api/tenant/language", json!({"default_locale": "fr"}))
            .await
            .status,
        400
    );
    assert_eq!(
        put("/api/tenant/language", json!({"default_locale": "de"}))
            .await
            .status,
        204
    );
    let me = send(&ctx.app, "GET", &ctx.a, "/api/me", Some(&c), None)
        .await
        .body;
    assert_eq!(me["tenant_locale"], "de");

    let (locale, subject, italian) = reset_mail(&ctx).await;
    assert_eq!(locale, "de");
    assert_ne!(subject, italian, "oggetto tradotto: {subject}");
    assert!(subject.starts_with("Passwort zurücksetzen · "), "{subject}");

    // anna sceglie l'italiano per sé: le sue email tornano in italiano
    assert_eq!(
        put("/api/me/locale", json!({"locale": "it"})).await.status,
        204
    );
    assert_eq!(reset_mail(&ctx).await.0, "it");
    assert_eq!(
        put("/api/me/locale", json!({"locale": "xx"})).await.status,
        400
    );
}

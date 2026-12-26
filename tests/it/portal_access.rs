//! L'accesso da «I miei dati»: la password cambiata da dentro (chiude le altre sessioni e avvisa),
//! l'email di accesso che passa a una nuova solo col link di conferma, e il testo delle
//! informative dei consensi, anche la versione accettata prima.

use crate::access::{last_message, token};
use crate::common::{Ctx, login, send, setup};
use crate::offers::{call, ok, person};
use crate::portal::account_for;
use app::sql::Fetch as _;
use app::{sql, tenancy};
use serde_json::{Value, json};

/// La mamma con l'account dal portale (password `password-della-persona`): id e cookie.
async fn mom(ctx: &Ctx, admin: &str, email: &str) -> (String, String) {
    let id = ok(call(
        ctx,
        admin,
        "POST",
        "/api/persons",
        Some(json!({"first_name": email.split('@').next(), "last_name": "Bassi", "birth_date": "1984-05-05", "email": email})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let cookie = account_for(ctx, admin, &id, email).await;
    (id, cookie)
}

async fn admin(ctx: &Ctx) -> String {
    login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap()
}

async fn sql_in(ctx: &Ctx, statement: &'static str, email: &str) {
    let tenant = ctx.tenant(&ctx.a).await;
    let email = email.to_owned();
    tenancy::run(tenant, async || {
        sql::query(statement).bind(&email).exec().await
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn password_cambiata_da_dentro(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let email = "marta.bassi@example.org";
    let (_, first) = mom(&ctx, &c, email).await;
    let second = login(&ctx.app, &ctx.a, email, "password-della-persona")
        .await
        .session_cookie
        .unwrap();
    let change = |cookie: String, current: &str, new: &str| {
        let body = json!({"current_password": current, "password": new});
        let ctx = &ctx;
        async move {
            send(
                &ctx.app,
                "PUT",
                &ctx.a,
                "/api/me/password",
                Some(&cookie),
                Some(body),
            )
            .await
        }
    };

    let wrong = change(first.clone(), "sbagliata", "nuova-password-1").await;
    assert_eq!(wrong.status, 400);
    assert_eq!(
        wrong.body["error"]["fields"]["current_password"],
        "auth.wrong_password"
    );
    let weak = change(first.clone(), "password-della-persona", "corta").await;
    assert_eq!(
        weak.body["error"]["fields"]["password"],
        "auth.password_too_short"
    );

    let done = change(first.clone(), "password-della-persona", "nuova-password-1").await;
    assert_eq!(done.status, 204);
    // questa sessione resta, col cookie nuovo; l'altra è chiusa
    let kept = done
        .session_cookie
        .expect("cookie della sessione rinnovata");
    assert_eq!(call(&ctx, &kept, "GET", "/api/me", None).await.status, 200);
    assert_eq!(
        call(&ctx, &second, "GET", "/api/me", None).await.status,
        401
    );
    let (template, _) = last_message(&ctx, &ctx.a, email).await.unwrap();
    assert_eq!(template, "account-password-changed");
    assert_eq!(
        login(&ctx.app, &ctx.a, email, "password-della-persona")
            .await
            .status,
        401
    );
    assert_eq!(
        login(&ctx.app, &ctx.a, email, "nuova-password-1")
            .await
            .status,
        204
    );

    // tentativi con la password attuale: oltre i 10 in 15 minuti si ferma anche quella giusta
    for _ in 0..7 {
        assert_eq!(
            change(kept.clone(), "sbagliata", "altra-password-1")
                .await
                .status,
            400
        );
    }
    let stopped = change(kept.clone(), "nuova-password-1", "altra-password-1").await;
    assert_eq!(stopped.body["error"]["code"], "auth.too_many_attempts");

    // senza password (solo link o passkey): niente cambio da qui, si sceglie dalla reimpostazione
    let other = "piero.senza@example.org";
    let (_, _) = mom(&ctx, &c, other).await;
    sql_in(
        &ctx,
        "update account set password_hash = null where email = $1",
        other,
    )
    .await;
    send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/auth/magic-link",
        None,
        Some(json!({"email": other})),
    )
    .await;
    let (_, payload) = last_message(&ctx, &ctx.a, other).await.unwrap();
    let link = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/auth/magic-link/confirmation",
        None,
        Some(json!({"token": token(&payload)})),
    )
    .await;
    let piero = link.session_cookie.unwrap();
    assert_eq!(
        ok(call(&ctx, &piero, "GET", "/api/me", None).await)["has_password"],
        false
    );
    let refused = change(piero, "qualsiasi", "nuova-password-1").await;
    assert_eq!(
        (
            refused.status.as_u16(),
            refused.body["error"]["code"].as_str()
        ),
        (409, Some("auth.no_password"))
    );
}

#[laravel::test]
async fn email_di_accesso_con_conferma(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let old = "marta.bassi@example.org";
    let new = "marta.nuova@example.org";
    let (_, m) = mom(&ctx, &c, old).await;
    let ask = |email: &str| {
        let (ctx, m, body) = (&ctx, m.clone(), json!({"email": email}));
        async move { call(ctx, &m, "POST", "/api/me/email-change", Some(body)).await }
    };
    let confirm = |token: String| {
        let ctx = &ctx;
        async move {
            send(
                &ctx.app,
                "POST",
                &ctx.a,
                "/api/auth/email-change/confirmation",
                None,
                Some(json!({"token": token})),
            )
            .await
        }
    };

    assert_eq!(
        ask("non-una-email").await.body["error"]["fields"]["email"],
        "person.email_invalid"
    );
    assert_eq!(
        ask("MARTA.bassi@example.org").await.body["error"]["code"],
        "auth.email_unchanged"
    );
    let taken = ask("Anna@example.org").await;
    assert_eq!(
        (
            taken.status.as_u16(),
            taken.body["error"]["fields"]["email"].as_str()
        ),
        (409, Some("auth.email_taken"))
    );

    assert_eq!(ask(new).await.status, 204);
    assert_eq!(
        ok(call(&ctx, &m, "GET", "/api/me", None).await)["pending_email"],
        new
    );
    let (template, payload) = last_message(&ctx, &ctx.a, new).await.unwrap();
    assert_eq!(template, "auth-email-change");
    let link = payload["secret_link"].as_str().unwrap();
    assert!(link.contains("/conferma-email?token="), "{link}");
    let (notice, notice_payload) = last_message(&ctx, &ctx.a, old).await.unwrap();
    assert_eq!(
        (notice.as_str(), notice_payload["email"].as_str()),
        ("account-email-change", Some(new))
    );
    // finché non si conferma vale l'email di prima
    assert_eq!(
        login(&ctx.app, &ctx.a, old, "password-della-persona")
            .await
            .status,
        204
    );
    assert_eq!(
        login(&ctx.app, &ctx.a, new, "password-della-persona")
            .await
            .status,
        401
    );

    assert_eq!(
        confirm("a".repeat(64)).await.body["error"]["code"],
        "auth.token_invalid"
    );
    // lo stesso token non vale su un altro ente
    let other = send(
        &ctx.app,
        "POST",
        &ctx.b,
        "/api/auth/email-change/confirmation",
        None,
        Some(json!({"token": token(&payload)})),
    )
    .await;
    assert_eq!(other.body["error"]["code"], "auth.token_invalid");
    assert_eq!(confirm(token(&payload)).await.status, 204);
    assert_eq!(
        confirm(token(&payload)).await.body["error"]["code"],
        "auth.token_invalid"
    );
    assert_eq!(
        login(&ctx.app, &ctx.a, new, "password-della-persona")
            .await
            .status,
        204
    );
    assert_eq!(
        login(&ctx.app, &ctx.a, old, "password-della-persona")
            .await
            .status,
        401
    );
    // le sessioni aperte si chiudono: chi ha chiesto il cambio rientra con la nuova email
    assert_eq!(call(&ctx, &m, "GET", "/api/me", None).await.status, 401);
    let m = login(&ctx.app, &ctx.a, new, "password-della-persona")
        .await
        .session_cookie
        .unwrap();
    let me = ok(call(&ctx, &m, "GET", "/api/me", None).await);
    assert_eq!(
        (me["email"].as_str(), me["pending_email"].as_str()),
        (Some(new), None)
    );

    // il cambio è nello storico, con l'account
    let tenant = ctx.tenant(&ctx.a).await;
    let authors: Vec<(Option<uuid::Uuid>,)> = tenancy::run(tenant, async || {
        sql::query("select account_id from audit_log where entity = 'account' and action = 'update' and after ->> 'email' = $1")
            .bind(new)
            .all()
            .await
    })
    .await
    .unwrap();
    assert!(
        !authors.is_empty() && authors.iter().all(|(a,)| a.is_some()),
        "{authors:?}"
    );

    // un link scaduto non vale
    let ask = |email: &str| {
        let (ctx, m, body) = (&ctx, m.clone(), json!({"email": email}));
        async move { call(ctx, &m, "POST", "/api/me/email-change", Some(body)).await }
    };
    assert_eq!(ask("marta.terza@example.org").await.status, 204);
    let (_, payload) = last_message(&ctx, &ctx.a, "marta.terza@example.org")
        .await
        .unwrap();
    sql_in(
        &ctx,
        "update auth_token set expires_at = now() - interval '1 minute'
                  where email = $1 and purpose = 'email_change'",
        "marta.terza@example.org",
    )
    .await;
    assert_eq!(
        confirm(token(&payload)).await.body["error"]["code"],
        "auth.token_invalid"
    );
    // un'email presa da un altro account fra la richiesta e la conferma
    assert_eq!(ask("marta.quarta@example.org").await.status, 204);
    let (_, payload) = last_message(&ctx, &ctx.a, "marta.quarta@example.org")
        .await
        .unwrap();
    mom(&ctx, &c, "marta.quarta@example.org").await;
    assert_eq!(
        confirm(token(&payload)).await.body["error"]["code"],
        "auth.email_taken"
    );
}

#[laravel::test]
async fn testo_delle_informative_dal_portale(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let (me, m) = mom(&ctx, &c, "marta.bassi@example.org").await;
    let stranger = person(&ctx, &c, "Ugo", "2016-01-01").await;
    let kid = person(&ctx, &c, "Teo", "2016-01-01").await;
    ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": me, "ward_id": kid, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    let entity = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(json!({"code": "banda", "name": "Banda",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await)["id"]
        .clone();
    let notice = |version: &'static str, publish: bool| {
        let (ctx, c, entity) = (&ctx, c.clone(), entity.clone());
        async move {
            let id = ok(call(ctx, &c, "POST", "/api/notices", Some(json!({"legal_entity_id": entity, "kind": "images",
                "version": version, "locale": "it", "title": "Immagini", "body": format!("Testo {version}."),
                "self_consent_age": 14, "guardian_signature_rule": "one"}))).await)["id"]
                .as_str().unwrap().to_owned();
            if publish {
                ok(call(
                    ctx,
                    &c,
                    "POST",
                    &format!("/api/notices/{id}/publication"),
                    None,
                )
                .await);
            }
            id
        }
    };
    let read = |who: &str, notice: &str| {
        let (ctx, m, path) = (
            &ctx,
            m.clone(),
            format!("/api/portal/people/{who}/notices/{notice}"),
        );
        async move { call(ctx, &m, "GET", &path, None).await }
    };

    let v1 = notice("1", true).await;
    ok(call(
        &ctx,
        &m,
        "POST",
        &format!("/api/portal/people/{me}/consents"),
        Some(json!({"notice_id": v1, "granted": true})),
    )
    .await);
    let v2 = notice("2", true).await;
    let draft = notice("3", false).await;

    let profile = ok(call(
        &ctx,
        &m,
        "GET",
        &format!("/api/portal/people/{me}/profile"),
        None,
    )
    .await);
    let consent: &Value = &profile["consents"][0];
    assert_eq!(
        (
            consent["notice_id"].as_str(),
            consent["older_version"].as_bool()
        ),
        (Some(v2.as_str()), Some(true))
    );
    // quella in vigore e quella accettata prima
    let now = ok(read(&me, &v2).await);
    assert_eq!(
        (now["version"].as_str(), now["body"].as_str()),
        (Some("2"), Some("<p>Testo 2.</p>"))
    );
    assert_eq!(ok(read(&me, &v1).await)["body"], "<p>Testo 1.</p>");
    // il figlio legge quella in vigore, non la ritirata che non ha mai accettato; né la bozza
    assert_eq!(read(&kid, &v2).await.status, 200);
    assert_eq!(read(&kid, &v1).await.status, 404);
    assert_eq!(read(&me, &draft).await.status, 404);
    // fuori dalla famiglia non esiste
    assert_eq!(read(&stranger, &v2).await.status, 404);
}

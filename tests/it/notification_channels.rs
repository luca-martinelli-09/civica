//! I canali delle notifiche di una persona e il bot Telegram: con Telegram acceso le comunicazioni
//! del centro notifiche arrivano anche lì, col bot dell'ente o con quello della piattaforma; con
//! l'email spenta non partono per email, ma gli accessi sì. Telegram è un finto in locale.

use crate::common::{TELEGRAM_SENT, login, send_queued, setup};
use crate::offers::call;
use app::messages::{NewEmail, enqueue_logged};
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};

/// Accoda per la persona un modello; restituisce i messaggi scritti, canale e stato, dopo l'invio.
async fn notify(tenant: uuid::Uuid, person: uuid::Uuid, template: &str) -> Vec<(String, String)> {
    let template = template.to_owned();
    tenancy::run(tenant, async || {
        sql::query("delete from message where person_id = $1")
            .bind(person)
            .exec()
            .await?;
        enqueue_logged(NewEmail {
            person_id: Some(person),
            recipient: "laura@example.org",
            template: &template,
            locale: "it",
            payload: json!({"name": "Laura", "tenant": "Ente", "title": "Prova generale", "body": "Alle 21"}),
            source: None,
        })
        .await
    })
    .await
    .unwrap();
    send_queued(tenant).await;
    tenancy::run(tenant, async || {
        sql::query("select channel, status from message where person_id = $1 order by channel")
            .bind(person)
            .all::<(String, String)>()
            .await
    })
    .await
    .unwrap()
}

fn pair(channel: &str, status: &str) -> (String, String) {
    (channel.to_owned(), status.to_owned())
}

#[laravel::test]
async fn telegram_e_email_per_persona(app: laravel::Application) {
    let ctx = setup(&app).await;
    // L'errore del client può contenere l'indirizzo completo, incluso il token nel percorso.
    let mut broken = app::AppState::clone(&laravel::resolve::<app::AppState>().await.unwrap());
    broken.telegram_api_base = Some("http://[".into());
    let fake = "123:test-token";
    let err = app::actions::telegram::username(&broken, fake)
        .await
        .unwrap_err();
    assert!(!format!("{err:?}").contains(fake));
    let err = app::actions::telegram::send(&broken, fake, "123", "prova")
        .await
        .unwrap_err();
    assert!(!format!("{err:?}").contains(fake));
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let a = ctx.tenant(&ctx.a).await;
    let created = call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Laura", "last_name": "Bianchi", "email": "laura@example.org"})),
    )
    .await;
    let person: uuid::Uuid = created.body["id"].as_str().unwrap().parse().unwrap();
    let path = &format!("/api/persons/{person}/notification-channels");

    // di serie: email accesa, Telegram spento, il bot della piattaforma c'è
    let shown = call(&ctx, &c, "GET", path, None).await.body;
    assert_eq!(
        shown,
        json!({"email": true, "telegram": false, "telegram_id": null, "telegram_bot": null, "telegram_available": true})
    );
    assert_eq!(
        notify(a, person, "announcement").await,
        vec![pair("email", "sent")]
    );

    // Telegram senza id, o con un id che non è un numero: no
    for body in [
        json!({"email": true, "telegram": true}),
        json!({"email": true, "telegram": true, "telegram_id": "@laura"}),
    ] {
        let r = call(&ctx, &c, "PUT", path, Some(body)).await;
        assert_eq!(
            (r.status.as_u16(), &r.body["error"]["code"]),
            (400, &json!("notification.invalid"))
        );
    }

    // La segreteria non può deviare le comunicazioni verso una chat non confermata.
    let attempt = call(
        &ctx,
        &c,
        "PUT",
        path,
        Some(json!({"email":false,"telegram":true,"telegram_id":"123456789"})),
    )
    .await;
    assert_eq!(attempt.status, 400);
    let path = "/api/portal/notification-channels";
    let person = tenancy::run(a, async || {
        sql::query("select person_id from account where email='anna@example.org'")
            .scalar_one::<uuid::Uuid>()
            .await
    })
    .await
    .unwrap();
    let verify = "/api/portal/notification-channels/verification";
    for chat in ["-123", "99"] {
        assert_eq!(
            call(&ctx, &c, "POST", verify, Some(json!({"telegram_id":chat})))
                .await
                .status,
            400
        );
    }
    let confirm = async || {
        let r = call(
            &ctx,
            &c,
            "POST",
            verify,
            Some(json!({"telegram_id":"123456789"})),
        )
        .await;
        assert_eq!(r.status, 204, "{}", r.body);
        let text = TELEGRAM_SENT.lock().unwrap().last().unwrap().1["text"]
            .as_str()
            .unwrap()
            .to_string();
        let code = text.split_whitespace().last().unwrap();
        let input = |code: &str| {
            Some(
                json!({"email":false,"telegram":true,"telegram_id":"123456789","verification_code":code}),
            )
        };
        assert_eq!(
            call(&ctx, &c, "PUT", path, input("sbagliato")).await.status,
            400
        );
        assert_eq!(call(&ctx, &c, "PUT", path, input(code)).await.status, 204);
    };
    confirm().await;
    let shown = call(&ctx, &c, "GET", path, None).await.body;
    assert_eq!(
        (&shown["email"], &shown["telegram"], &shown["telegram_id"]),
        (&json!(false), &json!(true), &json!("123456789"))
    );
    TELEGRAM_SENT.lock().unwrap().clear();
    let mut sent = notify(a, person, "announcement").await;
    sent.sort();
    assert_eq!(
        sent,
        vec![pair("email", "skipped"), pair("telegram", "sent")]
    );
    let (token, body) = TELEGRAM_SENT.lock().unwrap()[0].clone();
    assert_eq!(token, "1:bot-della-piattaforma");
    assert_eq!(body["chat_id"], "123456789");
    assert!(
        body["text"].as_str().unwrap().contains("Prova generale"),
        "{body}"
    );

    // un link d'accesso va solo per email, anche spenta
    assert_eq!(
        notify(a, person, "auth-magic-link").await,
        vec![pair("email", "sent")]
    );

    for template in ["account-password-changed", "account-email-change"] {
        assert_eq!(
            notify(a, person, template).await,
            vec![pair("email", "sent")]
        );
    }
    // il bot dell'ente: token rifiutato da Telegram no, giusto sì e manda lui
    let r = call(
        &ctx,
        &c,
        "PUT",
        "/api/telegram-bot",
        Some(json!({"token": "77:sbagliato"})),
    )
    .await;
    assert_eq!(r.status.as_u16(), 400);
    let r = call(
        &ctx,
        &c,
        "PUT",
        "/api/telegram-bot",
        Some(json!({"token": "77:buono"})),
    )
    .await;
    assert_eq!(r.body, json!({"username": "bot_77", "platform_bot": true}));
    assert_eq!(
        call(&ctx, &c, "GET", path, None).await.body["telegram"],
        false
    );
    confirm().await;
    TELEGRAM_SENT.lock().unwrap().clear();
    notify(a, person, "announcement").await;
    assert_eq!(TELEGRAM_SENT.lock().unwrap()[0].0, "77:buono");
    let leaked: i64 = tenancy::run(a, async || {
        sql::query(
            "select (select count(*) from audit_log where after::text like '%77:buono%')
                  + (select count(*) from telegram_bot where position('77:buono'::bytea in secret_enc) > 0)",
        )
        .scalar_one()
        .await
    })
    .await
    .unwrap();
    assert_eq!(leaked, 0, "il token è cifrato, anche nel registro");

    // La preferenza va ricontrollata anche dopo la messa in coda, con un indirizzo sospeso.
    let blocked = format!("sospeso-{a}@example.org");
    sqlx::query("insert into platform.email_suppression(email,kind,suppressed) values ($1,'permanent',true)")
        .bind(&blocked).execute(&ctx.owner).await.unwrap();
    TELEGRAM_SENT.lock().unwrap().clear();
    tenancy::run(a,async || {
        let message=||NewEmail{person_id:Some(person),recipient:&blocked,template:"announcement",
            locale:"it",payload:json!({"tenant":"Ente","title":"Avviso","body":"Prova"}),source:None};
        enqueue_logged(message()).await?;
        sql::query("insert into notification_preference(person_id,category,enabled) values($1,'news',false)")
            .bind(person).exec().await?;
        enqueue_logged(message()).await?;
        let n:i64=sql::query("select count(*) from message where person_id=$1 and channel='telegram' and status='queued'")
            .bind(person).scalar_one().await?;
        assert_eq!(n,1);
        Ok::<_,laravel::Error>(())
    }).await.unwrap();
    send_queued(a).await;
    assert!(TELEGRAM_SENT.lock().unwrap().is_empty());
    // tolto il bot dell'ente torna quello della piattaforma
    let r = call(&ctx, &c, "DELETE", "/api/telegram-bot", None).await;
    assert_eq!(r.status.as_u16(), 204);
    let shown = call(&ctx, &c, "GET", path, None).await.body;
    assert_eq!(shown["telegram_bot"], Value::Null);

    assert_eq!(shown["telegram"], false);
    let exposed: i64 = tenancy::run(a, async || {
        sql::query(
            "select count(*) from audit_log where entity='notification_channel' and
        (before::text like '%123456789%' or after::text like '%123456789%')",
        )
        .scalar_one()
        .await
    })
    .await
    .unwrap();
    assert_eq!(exposed, 0);
}

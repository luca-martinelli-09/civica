//! Il registro delle email inviate: elenco coi filtri e per ente, solo per chi ha
//! `email_log.manage`; ritentare tiene i segreti, annullare ferma l'invio, rinviare crea un
//! messaggio collegato; i non partiti restano nel registro; un rimbalzo segna il messaggio;
//! l'anteprima non mostra mai i segreti.

use crate::common::{Ctx, login, send, setup};
use crate::offerte::{call, ok};
use app::messages::{NewEmail, enqueue_logged};
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};
use uuid::Uuid;

async fn admin(ctx: &Ctx) -> String {
    login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap()
}

/// Un messaggio accodato nell'ente, col suo esito (`false` se non parte).
async fn enqueue(tenant: Uuid, to: &str, template: &'static str, payload: Value) -> (Uuid, bool) {
    let to = to.to_owned();
    tenancy::run(tenant, async || {
        enqueue_logged(NewEmail {
            person_id: None,
            recipient: &to,
            template,
            locale: "it",
            payload: payload.clone(),
            source: None,
        })
        .await
    })
    .await
    .unwrap()
}

/// Stato e payload di un messaggio.
async fn row(tenant: Uuid, id: Uuid) -> (String, i32, Value) {
    tenancy::run(tenant, async || {
        sql::query("select status, attempts, payload from message where id = $1")
            .bind(id)
            .one::<(String, i32, Value)>()
            .await
    })
    .await
    .unwrap()
}

fn run_id() -> String {
    Uuid::new_v4().simple().to_string()[..8].to_owned()
}

#[laravel::test]
async fn elenco_filtri_ente_e_permesso(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let tenant = ctx.tenant(&ctx.a).await;
    let run = run_id();
    let due = json!({"name": "Ada", "tenant": "Ente", "description": "Quota", "amount": "10,00 €", "date": "1/1"});
    enqueue(
        tenant,
        &format!("ada.{run}@example.org"),
        "installment-due",
        due.clone(),
    )
    .await;
    enqueue(
        tenant,
        &format!("bea.{run}@example.org"),
        "installment-overdue",
        due,
    )
    .await;

    let all = ok(call(&ctx, &c, "GET", &format!("/api/sent-emails?q={run}"), None).await);
    assert_eq!(all["total"], 2, "{all}");
    assert_eq!(all["items"][0]["status"], "queued");
    assert!(
        all["items"][0]["subject"].is_string(),
        "l'oggetto c'è da subito"
    );
    assert!(
        all["kinds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["code"] == "installment-due" && k["name"] != "installment-due"),
        "{all}"
    );
    let only = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/sent-emails?q={run}&template=installment-overdue&status=queued"),
        None,
    )
    .await);
    assert_eq!(only["total"], 1);
    assert!(
        only["items"][0]["recipient"]
            .as_str()
            .unwrap()
            .starts_with("bea.")
    );
    let none = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/sent-emails?q={run}&status=sent"),
        None,
    )
    .await);
    assert_eq!(none["total"], 0);
    let past = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/sent-emails?q={run}&to=2020-01-01"),
        None,
    )
    .await);
    assert_eq!(past["total"], 0);
    let r = call(&ctx, &c, "GET", "/api/sent-emails?status=boh", None).await;
    assert_eq!(r.status, 400);

    // l'altro ente non le vede, nemmeno per id
    let b = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let other = send(
        &ctx.app,
        "GET",
        &ctx.b,
        &format!("/api/sent-emails?q={run}"),
        Some(&b),
        None,
    )
    .await;
    assert_eq!(other.body["total"], 0, "{}", other.body);
    let id = all["items"][0]["id"].as_str().unwrap();
    let r = send(
        &ctx.app,
        "GET",
        &ctx.b,
        &format!("/api/sent-emails/{id}"),
        Some(&b),
        None,
    )
    .await;
    assert_eq!(r.status, 404);

    // senza il permesso no
    let reader = crate::soci::limited(&ctx, &c, "lettore", &["person.read"]).await;
    let r = call(&ctx, &reader, "GET", "/api/sent-emails", None).await;
    assert_eq!(r.status, 403);
    let r = call(
        &ctx,
        &reader,
        "POST",
        &format!("/api/sent-emails/{id}/cancel"),
        None,
    )
    .await;
    assert_eq!(r.status, 403);
}

#[laravel::test]
async fn ritenta_annulla_e_rinvia(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let tenant = ctx.tenant(&ctx.a).await;
    let mail = laravel::mail::fake();
    let run = run_id();
    let to = format!("ugo.{run}@example.org");

    // un link d'accesso fallito tiene il suo link per «Ritenta», che non si rivede né si rinvia
    let link = format!("https://x/accesso?token=segreto-{run}");
    let (magic, _) = enqueue(
        tenant,
        &to,
        "auth-magic-link",
        json!({"name": "Ugo", "tenant": "Ente", "secret_link": link}),
    )
    .await;
    app::delivery::mark_message(tenant, magic, "failed", None, Some("smtp giù"))
        .await
        .unwrap();
    assert_eq!(row(tenant, magic).await.2["secret_link"], link.as_str());
    let shown = ok(call(&ctx, &c, "GET", &format!("/api/sent-emails/{magic}"), None).await);
    assert_eq!(shown["status"], "failed");
    assert_eq!(shown["error"], "smtp giù");
    assert_eq!(shown["resend"], "none");
    assert!(shown["preview"].is_null());
    assert!(!shown.to_string().contains("segreto-"), "{shown}");
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/sent-emails/{magic}/resend"),
        Some(json!({"recipients": [to]})),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "sent_email.not_resendable",
        "{}",
        r.body
    );
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/sent-emails/{magic}/retry"),
        None,
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let (status, attempts, payload) = row(tenant, magic).await;
    assert_eq!((status.as_str(), attempts), ("queued", 0));
    assert_eq!(
        payload["secret_link"],
        link.as_str(),
        "ritentare tiene il link"
    );
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/sent-emails/{magic}/retry"),
        None,
    )
    .await;
    assert_eq!(r.body["error"]["code"], "sent_email.status");
    app::delivery::send_message(tenant, magic).await.unwrap();
    mail.assert_sent_where::<app::delivery::TenantEmail>(|sent| {
        sent.has_to(&to) && sent.mailable().text.contains(&link)
    });
    let (status, attempts, payload) = row(tenant, magic).await;
    assert_eq!((status.as_str(), attempts), ("sent", 1));
    assert!(
        payload.get("secret_link").is_none(),
        "inviato, il link esce"
    );

    // annullata in coda, il lavoro non la manda
    let other = format!("zeno.{run}@example.org");
    let due = json!({"name": "Zeno", "tenant": "Ente", "description": "Quota", "amount": "10,00 €", "date": "1/1"});
    let (queued, _) = enqueue(tenant, &other, "installment-due", due).await;
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/sent-emails/{queued}/cancel"),
        None,
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    app::delivery::send_message(tenant, queued).await.unwrap();
    assert!(
        !mail
            .sent::<app::delivery::TenantEmail>()
            .iter()
            .any(|sent| sent.has_to(&other))
    );
    assert_eq!(row(tenant, queued).await.0, "cancelled");
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/sent-emails/{queued}/cancel"),
        None,
    )
    .await;
    assert_eq!(r.body["error"]["code"], "sent_email.status");

    // rinviata a un altro indirizzo: un messaggio nuovo, collegato, che parte
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/sent-emails/{queued}/resend"),
        Some(json!({"recipients": [other]})),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "sent_email.status",
        "annullata non si rinvia"
    );
    let reminder = json!({"name": "Ugo", "tenant": "Ente", "description": "Quota", "amount": "10,00 €", "date": "1/1"});
    let (first, _) = enqueue(tenant, &to, "installment-due", reminder).await;
    app::delivery::send_message(tenant, first).await.unwrap();
    let copy_to = format!("Papà.{run}@Example.org");
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/sent-emails/{first}/resend"),
        Some(json!({"recipients": [copy_to, "non-una-email"]})),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "contact.email_invalid");
    let resent = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/sent-emails/{first}/resend"),
        Some(json!({"recipients": [copy_to]})),
    )
    .await);
    let copy_to = copy_to.to_lowercase();
    assert_eq!(resent[0]["recipient"], copy_to.as_str());
    assert_eq!(resent[0]["status"], "queued");
    let copy: Uuid = resent[0]["id"].as_str().unwrap().parse().unwrap();
    app::delivery::send_message(tenant, copy).await.unwrap();
    mail.assert_sent_where::<app::delivery::TenantEmail>(|sent| sent.has_to(&copy_to));
    let shown = ok(call(&ctx, &c, "GET", &format!("/api/sent-emails/{first}"), None).await);
    assert_eq!(shown["resends"][0]["id"], copy.to_string());
    assert_eq!(shown["resend"], "copy");
    assert!(
        shown["preview"].as_str().unwrap().contains("Ugo"),
        "{shown}"
    );
    let shown = ok(call(&ctx, &c, "GET", &format!("/api/sent-emails/{copy}"), None).await);
    assert_eq!(shown["resent_from_id"], first.to_string());
    assert!(shown["sent_by"].as_str().is_some(), "{shown}");
    // nel registro delle modifiche
    let audited: i64 = tenancy::run(tenant, async || {
        sql::query(
            "select count(*) from audit_log where entity = 'message' and entity_id = any($1)",
        )
        .bind(vec![magic, queued, copy])
        .scalar_one()
        .await
    })
    .await
    .unwrap();
    assert_eq!(audited, 3);
}

#[laravel::test]
async fn non_partite_rimbalzi_e_anteprima_senza_segreti(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let tenant = ctx.tenant(&ctx.a).await;
    let mail = laravel::mail::fake();
    let run = run_id();

    // un indirizzo sospeso: il messaggio resta nel registro, senza il link
    let blocked = format!("sospeso.{run}@example.org");
    sqlx::query("insert into platform.email_suppression (email, kind, suppressed) values ($1, 'permanent', true)")
        .bind(&blocked)
        .execute(&ctx.owner)
        .await
        .unwrap();
    let (skipped, queued) = enqueue(
        tenant,
        &blocked,
        "auth-password-reset",
        json!({"name": "Sara", "tenant": "Ente", "secret_link": "https://x/r?token=nascosto"}),
    )
    .await;
    assert!(!queued);
    let shown = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/sent-emails/{skipped}"),
        None,
    )
    .await);
    assert_eq!(
        (shown["status"].as_str(), shown["skip_reason"].as_str()),
        (Some("skipped"), Some("suppressed"))
    );
    assert!(row(tenant, skipped).await.2.get("secret_link").is_none());

    // l'anteprima del riepilogo senza il link per disiscriversi
    let digest =
        tenancy::run(tenant, async || {
            sql::query(
            "insert into message (channel, recipient, template, locale, payload, status)
             values ('email', $1, 'enrollments-digest', 'it', $2, 'failed') returning id",
        )
        .bind(format!("dig.{run}@example.org"))
        .bind(json!({"name": "Dina", "count": "1", "list": "- Lalla · Pallavolo", "tenant": "Ente",
                     "secret_unsubscribe": "https://x/disiscrizione/token-riservato"}))
        .scalar_one::<Uuid>()
        .await
        })
        .await
        .unwrap();
    let shown = ok(call(&ctx, &c, "GET", &format!("/api/sent-emails/{digest}"), None).await);
    let preview = shown["preview"].as_str().expect("anteprima");
    assert!(preview.contains("Lalla"), "{preview}");
    assert!(!shown.to_string().contains("token-riservato"), "{shown}");

    // il rimbalzo segna l'ultimo messaggio inviato all'indirizzo
    let bouncing = format!("rimbalza.{run}@example.org");
    let due = json!({"name": "Rita", "tenant": "Ente", "description": "Quota", "amount": "10,00 €", "date": "1/1"});
    let (sent, _) = enqueue(tenant, &bouncing, "installment-due", due).await;
    app::delivery::send_message(tenant, sent).await.unwrap();
    mail.assert_sent_where::<app::delivery::TenantEmail>(|m| m.has_to(&bouncing));
    // SAFETY: lo stesso valore del test delle notifiche, che non cambia dopo
    unsafe { std::env::set_var("EMAIL_WEBHOOK_SECRET", "segreto-di-prova") };
    let hook = crate::notifiche::send_hook(
        &ctx,
        "segreto-di-prova",
        json!({"email": bouncing.to_uppercase(), "kind": "permanent", "reason": "550 user unknown"}),
    )
    .await;
    assert_eq!(hook.body["message_marked"], true, "{}", hook.body);
    let shown = ok(call(&ctx, &c, "GET", &format!("/api/sent-emails/{sent}"), None).await);
    assert_eq!(shown["status"], "bounced");
    assert!(shown["error"].as_str().unwrap().contains("550"));
}

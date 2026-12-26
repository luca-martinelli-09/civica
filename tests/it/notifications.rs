//! Notifiche e salute delle email: chi spegne il riepilogo serale riceve comunque le comunicazioni
//! di servizio; un indirizzo che rimbalza è segnato nella scheda ed escluso; la segreteria riceve
//! un solo riepilogo serale.

use crate::common::{login, send, setup};
use crate::offers::{call, ok, person, structure};
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};

#[laravel::test]
async fn preferenze_disiscrizione_rimbalzi_e_riepilogo(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "pallavolo", "name": "Pallavolo",
        "offer_type_id": kind, "section_id": unit, "status": "published",
        "starts_on": "2026-01-01", "ends_on": "2026-12-31"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // l'elenco di soppressione è della piattaforma: indirizzi nuovi a ogni esecuzione
    let run = uuid::Uuid::new_v4().simple().to_string()[..8].to_owned();
    let coach_email = format!("gigi.{run}@example.org");
    let slow_email = format!("lenta.{run}@example.org");
    let adult = |first: &'static str, email: String| {
        let (ctx, c) = (&ctx, &c);
        async move {
            ok(call(
                ctx,
                c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first, "last_name": "Rete", "email": email})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let mom = adult("Mara", "mara.rete@example.org".into()).await;
    let coach = adult("Gigi", coach_email.clone()).await;
    let kid = person(&ctx, &c, "Lalla", "2015-05-05").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": kid})),
    )
    .await);
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let messages = |template: &'static str| async move {
        tenancy::run(tenant, async || {
            sql::query(
                "select recipient, payload from message where template = $1 order by recipient, queued_at",
            )
            .bind(template)
            .all::<(String, Value)>()
            .await
        })
        .await
        .unwrap()
    };
    let prefs = |cookie: String| {
        let ctx = &ctx;
        async move {
            ok(call(
                ctx,
                &cookie,
                "GET",
                "/api/portal/notification-preferences",
                None,
            )
            .await)
        }
    };

    // gli avvisi sono di tutti, il riepilogo è solo per la segreteria
    let m = crate::portal::account_for(&ctx, &c, &mom, "mara.rete@example.org").await;
    assert_eq!(
        prefs(m).await,
        json!([{"category": "news", "enabled": true}])
    );
    assert_eq!(
        prefs(c.clone()).await,
        json!([{"category": "news", "enabled": true}, {"category": "digest", "enabled": true}])
    );

    // il rimbalzo permanente dell'allenatore: segnato nella scheda ed escluso
    // SAFETY: solo questo test legge la variabile, che non cambia dopo
    let wrong = send_hook(
        &ctx,
        "sbagliato",
        json!({"email": coach_email, "kind": "permanent"}),
    )
    .await;
    assert_eq!(wrong.body["error"]["code"], "auth.token_invalid");
    let hook = send_hook(
        &ctx,
        "segreto-di-prova",
        json!({"email": coach_email.to_uppercase(), "kind": "permanent",
        "reason": "550 mailbox unavailable"}),
    )
    .await;
    assert_eq!(hook.body["suppressed"], true, "{}", hook.body);
    let flagged = || async {
        let card = ok(call(&ctx, &c, "GET", &format!("/api/persons/{coach}"), None).await);
        card["person"]["email_suppressed"]
            .as_bool()
            .or(card["email_suppressed"].as_bool())
    };
    // il rimbalzo è di tutta la piattaforma: lo vede solo l'ente che ha già scritto a quell'indirizzo
    assert_eq!(flagged().await, Some(false));
    app::tenancy::run(tenant, async || {
        app::sql::query(
            "insert into message (person_id, recipient, template, locale, status)
             values ($1::uuid, $2, 'auth-magic-link', 'it', 'sent')",
        )
        .bind(&coach)
        .bind(&coach_email)
        .exec()
        .await
    })
    .await
    .unwrap();
    assert_eq!(flagged().await, Some(true));
    // tre rimbalzi temporanei sospendono, due no
    for (i, expect) in [(1, false), (2, false), (3, true)] {
        let r = send_hook(
            &ctx,
            "segreto-di-prova",
            json!({"email": slow_email, "kind": "temporary"}),
        )
        .await;
        assert_eq!(r.body["suppressed"], expect, "rimbalzo {i}");
    }

    // il riepilogo serale: una volta al giorno, a chi gestisce le iscrizioni
    let evening: chrono::DateTime<chrono::Utc> = sqlx::query_scalar(
        "select greatest(now() + interval '1 minute',
                         (date_trunc('day', now() at time zone 'Europe/Rome') + interval '19 hours 30 minutes')
                             at time zone 'Europe/Rome')",
    )
    .fetch_one(&ctx.owner)
    .await
    .unwrap();
    app::actions::notifications::send_digests(evening, Some(tenant), "localhost", false)
        .await
        .unwrap();
    app::actions::notifications::send_digests(
        evening + chrono::Duration::minutes(30),
        Some(tenant),
        "localhost",
        false,
    )
    .await
    .unwrap();
    let digests = messages("enrollments-digest").await;
    assert_eq!(digests.len(), 1, "{digests:?}");
    assert_eq!(digests[0].0, "anna@example.org");
    assert!(digests[0].1["list"].as_str().unwrap().contains("Lalla"));
    // il link per disiscriversi: il suo token (il link nel payload lo toglie il worker dopo l'invio)
    let tokens = tenancy::run(tenant, async || {
        let tokens: i64 =
            sql::query("select count(*) from unsubscribe_token where category = 'digest'")
                .scalar_one()
                .await?;
        Ok::<_, laravel::Error>(tokens)
    })
    .await
    .unwrap();
    assert_eq!(tokens, 1, "il riepilogo porta il link per disiscriversi");

    // la segreteria spegne il riepilogo dal portale
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/portal/notification-preferences",
        Some(json!({"category": "digest", "enabled": false})),
    )
    .await);
    assert_eq!(
        prefs(c.clone()).await,
        json!([{"category": "news", "enabled": true}, {"category": "digest", "enabled": false}])
    );

    // ma le comunicazioni di servizio arrivano comunque
    let r = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/auth/password-reset",
        None,
        Some(json!({"email": "anna@example.org"})),
    )
    .await;
    assert!(r.status.is_success());
    assert_eq!(messages("auth-password-reset").await.len(), 1);
}

pub(crate) async fn send_hook(
    ctx: &crate::common::Ctx,
    secret: &str,
    body: Value,
) -> crate::common::Resp {
    use axum::body::Body;
    use axum::http::{Request, header};
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let req = Request::builder()
        .method("POST")
        .uri("/api/webhooks/email")
        .header(header::HOST, "localhost:5173")
        .header(header::CONTENT_TYPE, "application/json")
        .header("x-webhook-secret", secret)
        .body(Body::from(body.to_string()))
        .unwrap();
    let res = ctx.app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    crate::common::Resp {
        status,
        session_cookie: None,
        body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        raw: bytes.to_vec(),
    }
}

#[laravel::test]
async fn centro_notifiche_senza_i_link_di_accesso(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let ada = ok(call(&ctx, &c, "POST", "/api/persons",
        Some(json!({"first_name": "Ada", "last_name": "Campana", "email": "ada.campana@example.org"}))).await)["id"]
        .as_str().unwrap().to_owned();
    let a = crate::portal::account_for(&ctx, &c, &ada, "ada.campana@example.org").await;
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    // un elenco lungo: l'estratto si accorcia, il testo intero resta tutto
    let list = std::iter::once("- Niente prove · Pallavolo".to_owned())
        .chain((1..=30).map(|n| format!("- Prova numero {n} · Calcio")))
        .collect::<Vec<_>>()
        .join("\n");
    let booking = uuid::Uuid::new_v4();
    let estimate = uuid::Uuid::new_v4();
    tenancy::run(tenant, async || {
        for (template, payload, source) in [
            (
                "enrollments-digest",
                json!({"name": "Ada", "count": "31", "list": list, "tenant": "Prove sospese",
                "secret_unsubscribe": "https://x/disiscrizione/abc"}),
                None,
            ),
            // un modello che non si compone più: niente estratto né testo
            ("modello-sparito", json!({"name": "Ada"}), None),
            (
                "auth-magic-link",
                json!({"name": "Ada", "tenant": "Ente", "secret_link": "https://x/accesso?token=abc"}),
                None,
            ),
            // già inviata: il link segreto per gestire la prenotazione è stato tolto
            (
                "booking",
                json!({"name": "Ada", "status": "confirmed", "space": "Campo", "when": "martedì",
                "code": "X1", "amount": "", "reason": "", "tenant": "Ente"}),
                Some(("booking", booking)),
            ),
            // un documento inviato: il PDF allegato è stato tolto, il nome resta
            (
                "document-email",
                json!({"subject": "Preventivo", "body": "In allegato il preventivo.", "tenant": "Ente",
                "attachment_name": "preventivo.pdf"}),
                Some(("estimate", estimate)),
            ),
        ] {
            sql::query(
                "insert into message (person_id, channel, recipient, template, locale, payload, status,
                                      source_type, source_id)
                         values ($1::uuid, 'email', 'ada.campana@example.org', $2, 'it', $3, 'sent', $4, $5)",
            )
            .bind(&ada)
            .bind(template)
            .bind(payload)
            .bind(source.map(|s| s.0))
            .bind(source.map(|s| s.1))
            .exec().await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    let center = ok(call(&ctx, &a, "GET", "/api/notifications", None).await);
    assert_eq!(center["unread"], 4, "{center}");
    let all = center["items"].as_array().unwrap();
    assert_eq!(all.len(), 4, "il link di accesso non si rimostra");
    let pick = |t: &str| all.iter().find(|i| i["template"] == t).unwrap().clone();
    assert!(
        pick("booking")["excerpt"]
            .as_str()
            .unwrap()
            .contains("è confermata"),
        "il testo si compone anche senza il link tolto dopo l'invio: {center}"
    );
    assert!(
        pick("booking")["body"]
            .as_str()
            .unwrap()
            .contains(&format!("/portale/prenotazioni/{booking}")),
        "al posto del link tolto c'è la pagina della prenotazione nell'area riservata: {center}"
    );
    let sent = pick("document-email");
    assert_eq!(sent["attachment"]["name"], "preventivo.pdf", "{center}");
    let attachment = sent["attachment"]["url"].as_str().unwrap().to_owned();
    assert_eq!(
        attachment,
        format!(
            "/api/notifications/{}/attachment",
            sent["id"].as_str().unwrap()
        )
    );
    assert!(pick("booking")["attachment"].is_null());
    // l'allegato è solo di chi l'ha ricevuto
    assert_eq!(call(&ctx, &c, "GET", &attachment, None).await.status, 404);
    let items = [pick("enrollments-digest")];
    assert_eq!(items[0]["unread"].as_bool(), Some(true));
    assert!(
        !items[0]["excerpt"]
            .as_str()
            .unwrap()
            .contains("disiscrizione")
    );
    assert!(
        items[0]["excerpt"]
            .as_str()
            .unwrap()
            .contains("Niente prove"),
        "{center}"
    );
    let (excerpt, body) = (
        items[0]["excerpt"].as_str().unwrap(),
        items[0]["body"].as_str().unwrap(),
    );
    assert!(excerpt.ends_with('…'), "{excerpt}");
    assert!(
        body.contains("Prova numero 30") && !body.contains("disiscrizione"),
        "{body}"
    );
    let gone = pick("modello-sparito");
    assert_eq!(
        (gone["excerpt"].as_str(), gone["body"].as_str()),
        (Some(""), Some(""))
    );
    // la segreteria non vede le comunicazioni di Ada fra le sue
    assert_eq!(
        ok(call(&ctx, &c, "GET", "/api/notifications", None).await)["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|i| i["subject"]
                .as_str()
                .unwrap_or("")
                .contains("Prove sospese"))
            .count(),
        0
    );

    assert_eq!(
        call(&ctx, &a, "POST", "/api/notifications/seen", None)
            .await
            .status,
        204
    );
    let center = ok(call(&ctx, &a, "GET", "/api/notifications", None).await);
    assert_eq!(
        (
            center["unread"].as_i64(),
            center["items"][0]["unread"].as_bool()
        ),
        (Some(0), Some(false))
    );
}

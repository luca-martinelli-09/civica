//! Safeguarding: responsabile, codice di condotta con l'elenco di chi non l'ha accettato,
//! segnalazioni riservate che legge solo il responsabile in carica (nemmeno l'amministratore).

use crate::common::{login, setup};
use crate::offerte::{call, ok, structure};
use app::models::{Message, SafeguardingReport};
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};

#[laravel::test]
async fn segnalazione_letta_solo_dal_responsabile(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let entity: String = ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"]
        [0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let person = |first: &'static str, email: &'static str| {
        let (ctx, c) = (&ctx, &c);
        async move {
            ok(call(
                ctx,
                c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first, "last_name": "Verdi", "email": email})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let giulia = person("Giulia", "giulia.tutela@example.org").await;
    let marco = person("Marco", "marco.tutela@example.org").await;
    let sara = person("Sara", "sara.tutela@example.org").await;
    for p in [&marco, &sara] {
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/engagements",
            Some(json!({"person_id": p, "section_id": unit,
            "classification": "volunteer", "role": "assistant", "valid_from": "2026-01-01"})),
        )
        .await);
    }
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/legal-entities/{entity}/safeguarding-officer"),
        Some(json!({"person_id": giulia, "contact_email": null, "public": true})),
    )
    .await);
    let publish = |title: &'static str| {
        let (ctx, c, entity) = (&ctx, &c, &entity);
        async move {
            ok(call(ctx, c, "POST", &format!("/api/legal-entities/{entity}/conduct-codes"),
                Some(json!({"title": title, "body": "Rispetto, ascolto, mai da soli con un minore.", "renew_months": 12}))).await)
        }
    };
    let v1 = publish("Codice di condotta").await;
    assert_eq!(v1["version"], 1);
    assert_eq!(
        pending(&ctx, &c, &entity).await,
        ["Marco Verdi", "Sara Verdi"]
    );

    // Marco accetta dal portale, Sara su carta: l'elenco si svuota
    let m = crate::portale::account_for(&ctx, &c, &marco, "marco.tutela@example.org").await;
    let mine = ok(call(&ctx, &m, "GET", "/api/portal/conduct", None).await);
    assert_eq!(mine.as_array().unwrap().len(), 1, "{mine}");
    ok(call(
        &ctx,
        &m,
        "POST",
        "/api/portal/conduct/acceptance",
        Some(json!({"conduct_code_id": v1["id"], "person_id": marco})),
    )
    .await);
    // per qualcun altro no
    let r = call(
        &ctx,
        &m,
        "POST",
        "/api/portal/conduct/acceptance",
        Some(json!({"conduct_code_id": v1["id"], "person_id": sara})),
    )
    .await;
    assert_eq!(r.status, 404);
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{sara}/conduct-acceptance"),
        Some(json!({"conduct_code_id": v1["id"]})),
    )
    .await);
    assert!(pending(&ctx, &c, &entity).await.is_empty());
    assert!(
        ok(call(&ctx, &m, "GET", "/api/portal/conduct", None).await)
            .as_array()
            .unwrap()
            .is_empty()
    );
    // una nuova versione va riaccettata
    publish("Codice di condotta 2027").await;
    assert_eq!(
        pending(&ctx, &c, &entity).await,
        ["Marco Verdi", "Sara Verdi"]
    );

    // Marco segnala, una volta firmando e una in forma anonima
    let channels = ok(call(&ctx, &m, "GET", "/api/portal/safeguarding", None).await);
    assert_eq!(channels[0]["officer_name"], "Giulia Verdi");
    assert_eq!(channels[0]["is_officer"], false);
    for (body, anonymous) in [
        ("Un allenatore urla contro i ragazzi", false),
        ("Ho visto foto dei bambini sul telefono di un adulto", true),
    ] {
        ok(call(
            &ctx,
            &m,
            "POST",
            "/api/portal/safeguarding-reports",
            Some(json!({"legal_entity_id": entity, "body": body, "anonymous": anonymous})),
        )
        .await);
    }

    // nessun altro le legge: né l'amministratore né chi le ha scritte
    for who in [&c, &m] {
        assert!(
            ok(call(&ctx, who, "GET", "/api/safeguarding-reports", None).await)
                .as_array()
                .unwrap()
                .is_empty()
        );
    }
    let g = crate::portale::account_for(&ctx, &c, &giulia, "giulia.tutela@example.org").await;
    let list = ok(call(&ctx, &g, "GET", "/api/safeguarding-reports", None).await);
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 2);
    assert!(
        list.iter().all(|r| r.get("body").is_none()),
        "l'elenco non ha il testo"
    );
    let anon = list.iter().find(|r| r["reporter_name"].is_null()).unwrap();
    let id = anon["id"].as_str().unwrap();
    for who in [&c, &m] {
        assert_eq!(
            call(
                &ctx,
                who,
                "GET",
                &format!("/api/safeguarding-reports/{id}"),
                None
            )
            .await
            .status,
            404
        );
        assert_eq!(
            call(
                &ctx,
                who,
                "POST",
                &format!("/api/safeguarding-reports/{id}/status"),
                Some(json!({"status": "closed"}))
            )
            .await
            .status,
            404
        );
    }
    let detail = ok(call(
        &ctx,
        &g,
        "GET",
        &format!("/api/safeguarding-reports/{id}"),
        None,
    )
    .await);
    assert_eq!(
        detail["body"],
        "Ho visto foto dei bambini sul telefono di un adulto"
    );
    ok(call(
        &ctx,
        &g,
        "POST",
        &format!("/api/safeguarding-reports/{id}/status"),
        Some(json!({"status": "in_progress"})),
    )
    .await);

    // nel database: testo cifrato, anonima senza persona, nessuna traccia di chi l'ha scritta
    // nell'audit, la lettura del responsabile sì; l'email al responsabile non ha il testo
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let report_id: uuid::Uuid = id.parse().unwrap();
    let (report, audits, mails) = tenancy::run(tenant, async || {
        let report = SafeguardingReport::find_or_fail(report_id).await?;
        let audits: Vec<(String, Option<uuid::Uuid>)> = sql::query(
            "select action, entity_id from audit_log where entity = 'safeguarding_report' order by id",
        )
        .all()
        .await?;
        let mails: Vec<Value> = Message::query()
            .filter(Message::template.eq("safeguarding-report"))
            .filter(Message::recipient.eq("giulia.tutela@example.org"))
            .get()
            .await?
            .into_iter()
            .map(|m| m.payload)
            .collect();
        Ok::<_, laravel::Error>((report, audits, mails))
    })
    .await
    .unwrap();
    assert!(report.reporter_person_id.is_none());
    assert!(!String::from_utf8_lossy(&report.body_enc).contains("telefono"));
    assert_eq!(
        audits,
        [
            ("read".to_owned(), Some(report_id)),
            ("update".to_owned(), Some(report_id))
        ]
    );
    assert_eq!(mails.len(), 2);
    assert!(
        mails
            .iter()
            .all(|p| !p.to_string().contains("telefono") && !p.to_string().contains("urla"))
    );

    // cambia il responsabile: Giulia non legge più, Sara sì
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/legal-entities/{entity}/safeguarding-officer"),
        Some(json!({"person_id": sara, "contact_email": "tutela@example.org", "public": false})),
    )
    .await);
    assert!(
        ok(call(&ctx, &g, "GET", "/api/safeguarding-reports", None).await)
            .as_array()
            .unwrap()
            .is_empty()
    );
    let s = crate::portale::account_for(&ctx, &c, &sara, "sara.tutela@example.org").await;
    assert_eq!(
        ok(call(&ctx, &s, "GET", "/api/safeguarding-reports", None).await)
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let overview = ok(call(&ctx, &c, "GET", "/api/safeguarding", None).await);
    assert_eq!(
        overview[0]["officer"]["contact_email"],
        "tutela@example.org"
    );
    assert_eq!(overview[0]["code"]["version"], 2);
}

/// Chi non ha accettato la versione in vigore, per nome.
async fn pending(ctx: &crate::common::Ctx, c: &str, entity: &str) -> Vec<String> {
    let url = format!("/api/conduct-pending?legal_entity_id={entity}");
    let mut names: Vec<String> = ok(call(ctx, c, "GET", &url, None).await)
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["person_name"].as_str().unwrap().to_owned())
        .collect();
    names.sort();
    names
}

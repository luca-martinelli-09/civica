//! Informative versionate e consensi: per un bambino il consenso immagini con entrambi i genitori
//! resta "manca una firma" finché non firma anche il secondo; a 14 anni l'interessato decide da sé
//! e deve confermare il consenso dato dal tutore; una nuova versione ritira la precedente.

use crate::common::{Ctx, login, send, setup};
use chrono::Duration;
use serde_json::{Value, json};

async fn call(
    ctx: &Ctx,
    cookie: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, method, &ctx.a, path, Some(cookie), body).await
}

fn ok(r: crate::common::Resp) -> Value {
    assert!(r.status.is_success(), "{} {}", r.status, r.body);
    r.body
}

async fn person(ctx: &Ctx, c: &str, body: Value) -> String {
    ok(call(ctx, c, "POST", "/api/persons", Some(body)).await)["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

async fn consents(ctx: &Ctx, c: &str, who: &str) -> Value {
    ok(call(ctx, c, "GET", &format!("/api/persons/{who}/consents"), None).await)
}

fn years_ago(y: i64) -> String {
    (app::tenancy::today_offline() - Duration::days(365 * y + 30)).to_string()
}

#[laravel::test]
async fn consensi_dei_minori_e_versioni(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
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
    let notice = |version: &str, rule: &str| {
        json!({"legal_entity_id": entity, "kind": "images", "version": version, "locale": "it",
            "title": "Consenso immagini", "body": "Foto e video delle attività.",
            "self_consent_age": 14, "guardian_signature_rule": rule})
    };
    let v1 = ok(call(&ctx, &c, "POST", "/api/notices", Some(notice("1", "both"))).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // in bozza non vale
    assert!(
        consents(
            &ctx,
            &c,
            &person(&ctx, &c, json!({"first_name": "Eva", "last_name": "Blu"})).await
        )
        .await
        .as_array()
        .unwrap()
        .is_empty()
    );
    assert_eq!(
        call(
            &ctx,
            &c,
            "POST",
            &format!("/api/notices/{v1}/publication"),
            None
        )
        .await
        .status,
        204
    );
    let edit = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/notices/{v1}"),
        Some(notice("1", "one")),
    )
    .await;
    assert_eq!(edit.body["error"]["code"], "notice.published");

    let kid = person(
        &ctx,
        &c,
        json!({"first_name": "Leo", "last_name": "Sole", "birth_date": years_ago(11)}),
    )
    .await;
    let teen = person(
        &ctx,
        &c,
        json!({"first_name": "Mia", "last_name": "Sole", "birth_date": years_ago(15)}),
    )
    .await;
    let mom = person(&ctx, &c, json!({"first_name": "Ada", "last_name": "Sole"})).await;
    let dad = person(&ctx, &c, json!({"first_name": "Ugo", "last_name": "Sole"})).await;
    for (g, w) in [(&mom, &kid), (&dad, &kid), (&mom, &teen)] {
        ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": g, "ward_id": w, "kind": "parent",
            "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    }

    let give = |who: &str, by: Option<&str>, granted: bool| {
        (
            format!("/api/persons/{who}/consents"),
            json!({"notice_id": v1, "granted": granted, "given_by_person_id": by}),
        )
    };
    let (path, body) = give(&kid, None, true);
    let alone = call(&ctx, &c, "POST", &path, Some(body)).await;
    assert_eq!(alone.body["error"]["code"], "consent.guardian_required");
    let (path, body) = give(&kid, Some(&mom), true);
    assert_eq!(call(&ctx, &c, "POST", &path, Some(body)).await.status, 204);
    let now = consents(&ctx, &c, &kid).await;
    assert_eq!(now[0]["status"], "pending_signature", "manca il papà");
    let (path, body) = give(&kid, Some(&dad), true);
    assert_eq!(call(&ctx, &c, "POST", &path, Some(body)).await.status, 204);
    assert_eq!(consents(&ctx, &c, &kid).await[0]["status"], "granted");
    let (path, body) = give(&kid, Some(&dad), false);
    assert_eq!(call(&ctx, &c, "POST", &path, Some(body)).await.status, 204);
    let revoked = consents(&ctx, &c, &kid).await;
    assert_eq!(revoked[0]["status"], "revoked");
    assert_eq!(revoked[0]["history"].as_array().unwrap().len(), 3);

    // a 15 anni decide da sé: il consenso della mamma va confermato
    let (path, body) = give(&teen, Some(&mom), true);
    assert_eq!(call(&ctx, &c, "POST", &path, Some(body)).await.status, 204);
    let teen_now = consents(&ctx, &c, &teen).await;
    assert_eq!(
        (
            teen_now[0]["status"].clone(),
            teen_now[0]["subject_decides"].clone()
        ),
        (json!("to_confirm"), json!(true))
    );
    let (path, body) = give(&teen, None, true);
    assert_eq!(call(&ctx, &c, "POST", &path, Some(body)).await.status, 204);
    assert_eq!(consents(&ctx, &c, &teen).await[0]["status"], "granted");

    // la versione 2 ritira la 1: il consenso dato alla 1 resta, segnato
    let v2 = ok(call(&ctx, &c, "POST", "/api/notices", Some(notice("2", "one"))).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/notices/{v2}/publication"),
        None,
    )
    .await);
    let teen_v2 = consents(&ctx, &c, &teen).await;
    assert_eq!(
        (
            teen_v2[0]["version"].clone(),
            teen_v2[0]["older_version"].clone()
        ),
        (json!("2"), json!(true))
    );
    let all = ok(call(&ctx, &c, "GET", "/api/notices", None).await);
    let retired = all
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == v1.as_str())
        .unwrap();
    assert!(retired["retired_at"].is_string());

    // un tutore solo con la dichiarazione, se i tutori sono due
    let privacy = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/notices",
        Some(json!({"legal_entity_id": entity, "kind": "privacy",
        "version": "2027", "locale": "it", "title": "Informativa", "body": "Testo.",
        "guardian_signature_rule": "one_with_declaration"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/notices/{privacy}/publication"),
        None,
    )
    .await);
    let path = format!("/api/persons/{kid}/consents");
    let missing = call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(json!({"notice_id": privacy, "granted": true, "given_by_person_id": mom})),
    )
    .await;
    assert_eq!(
        missing.body["error"]["code"],
        "consent.declaration_required"
    );
    let with = json!({"notice_id": privacy, "granted": true, "given_by_person_id": mom, "declaration": true});
    assert_eq!(call(&ctx, &c, "POST", &path, Some(with)).await.status, 204);

    // nel file di configurazione: le informative in vigore e le bozze, mai le ritirate
    let exported = call(&ctx, &c, "GET", "/api/config/export", None).await;
    let yaml = String::from_utf8(exported.raw.clone()).unwrap();
    assert!(
        yaml.contains("notices:") && yaml.contains("Foto e video"),
        "{yaml}"
    );
    let dry = |yaml: String| {
        let ctx = &ctx;
        let c = c.clone();
        async move {
            call(
                ctx,
                &c,
                "POST",
                "/api/config/import",
                Some(json!({"yaml": yaml, "mode": "dry_run", "code": null, "confirm": []})),
            )
            .await
        }
    };
    let changed = dry(yaml.replace("Foto e video delle attività.", "Altro testo.")).await;
    assert_eq!(
        changed.body["error"]["code"], "config.invalid",
        "{}",
        changed.body
    );
    let v3 = "format_version: '1'\nformat: 3\nnotices:\n- legal_entity: banda\n  kind: images\n  version: '3'\n  locale: it\n  title: Immagini\n  body: Nuovo testo.\n  published: true\n";
    let added = dry(v3.into()).await;
    let notices = added.body["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["section"] == "notices")
        .unwrap()
        .clone();
    assert_eq!(
        notices["added"],
        json!(["banda/images/3/it"]),
        "{}",
        added.body
    );
}

/// Il testo di un'informativa esce sempre in HTML sicuro: ripulito se è formattato, coi suoi
/// paragrafi se è testo semplice, anche quello salvato prima dell'editor.
#[laravel::test]
async fn informativa_formattata(app: laravel::Application) {
    use app::sql::Fetch as _;
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let entity = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(
            json!({"code": "formati", "name": "Formati", "legal_form": "aps",
            "tax_code": "01234567897", "fiscal_year_start_month": 1}),
        ),
    )
    .await)["id"]
        .clone();
    let notice = |version: &str, body: &str| {
        json!({"legal_entity_id": entity, "kind": "privacy", "version": version, "locale": "it",
            "title": "Informativa", "body": body, "guardian_signature_rule": "one"})
    };
    let rich = "<h2>Finalità</h2><p onclick=\"x()\">Ciao<script>alert(1)</script></p>\
                <table><tbody><tr><td><p>Soci</p></td></tr></tbody></table>";
    let made = ok(call(&ctx, &c, "POST", "/api/notices", Some(notice("1", rich))).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let body_of = async |id: &str| {
        let all = ok(call(&ctx, &c, "GET", "/api/notices", None).await);
        all.as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == id)
            .unwrap()["body"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let clean =
        "<h2>Finalità</h2><p>Ciao</p><table><tbody><tr><td><p>Soci</p></td></tr></tbody></table>";
    assert_eq!(body_of(&made).await, clean);

    // com'erano i testi prima dell'editor, e uno che nel database non è pulito
    for (stored, shown) in [
        (
            "Titolare: noi & voi.\nVia Roma\n\nFine",
            "<p>Titolare: noi &amp; voi.<br>Via Roma</p><p>Fine</p>",
        ),
        ("<p>a<img src=x onerror=alert(1)></p>", "<p>a</p>"),
    ] {
        app::tenancy::run(ctx.tenant(&ctx.a).await, async || {
            app::sql::query("update notice set body = $2 where id = $1::uuid")
                .bind(&made)
                .bind(stored)
                .exec()
                .await
        })
        .await
        .unwrap();
        assert_eq!(body_of(&made).await, shown);
    }

    // solo tag vuoti: non c'è niente da leggere
    let blank = call(
        &ctx,
        &c,
        "POST",
        "/api/notices",
        Some(notice("2", "<p></p><p><br></p>")),
    )
    .await;
    assert_eq!(blank.body["error"]["code"], "notice.invalid");
}

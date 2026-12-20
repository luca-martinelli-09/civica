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
    let q = "/api/queries/preview?q=consents%3F%24select%3Dstatus%2CeffectiveStatus";
    let view = ok(call(&ctx, &c, "GET", q, None).await);
    assert_eq!(view["rows"][0], json!(["Dato", "In attesa di firma"]));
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

/// Un modulo cartaceo firmato prima della pubblicazione dell'informativa: la data della firma
/// ordina lo storico, il canale è `paper`, la casella non spuntata è un rifiuto (`denied`), non una
/// revoca; una data futura e un canale sconosciuto si rifiutano.
#[laravel::test]
async fn consensi_da_modulo_cartaceo(app: laravel::Application) {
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
            json!({"code": "moduli", "name": "Moduli", "legal_form": "aps",
            "tax_code": "01234567897", "fiscal_year_start_month": 1}),
        ),
    )
    .await)["id"]
        .clone();
    let mut notices = vec![];
    for kind in ["images", "marketing"] {
        let id = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/notices",
            Some(json!({
            "legal_entity_id": entity, "kind": kind, "version": "1", "locale": "it",
            "title": kind, "body": "Testo.", "guardian_signature_rule": "one"})),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/notices/{id}/publication"),
            None,
        )
        .await);
        notices.push(id);
    }
    let who = person(&ctx, &c, json!({"first_name": "Ugo", "last_name": "Prato"})).await;
    let path = format!("/api/persons/{who}/consents");
    let today = app::tenancy::today_offline();
    let act = |notice: &str, granted: bool, on: Option<String>, channel: &str| json!({"notice_id": notice, "granted": granted, "given_on": on, "channel": channel});

    // prima il consenso inserito oggi allo sportello, poi la revoca firmata su carta il mese scorso:
    // conta la data della firma, quindi l'ultimo atto è il consenso di oggi
    let last_month = (today - Duration::days(30)).to_string();
    ok(call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(act(&notices[0], true, None, "desk")),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(act(&notices[0], false, Some(last_month.clone()), "paper")),
    )
    .await);
    // casella non spuntata: un no senza consenso prima
    ok(call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(act(&notices[1], false, Some(last_month.clone()), "paper")),
    )
    .await);

    let all = consents(&ctx, &c, &who).await;
    let of = |kind: &str| {
        all.as_array()
            .unwrap()
            .iter()
            .find(|x| x["kind"] == kind)
            .unwrap()
            .clone()
    };
    let images = of("images");
    assert_eq!(images["status"], "granted", "{images}");
    let history = images["history"].as_array().unwrap();
    assert_eq!(history[0]["given_on"], last_month.as_str());
    assert_eq!(history[0]["channel"], "paper");
    assert_eq!(history[1]["given_on"], today.to_string());
    assert_eq!(history[1]["channel"], "desk");
    assert_eq!(of("marketing")["status"], "denied");

    let future = call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(act(
            &notices[0],
            true,
            Some((today + Duration::days(1)).to_string()),
            "paper",
        )),
    )
    .await;
    assert_eq!(future.body["error"]["code"], "consent.future_date");
    let channel = call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(act(&notices[0], true, None, "online")),
    )
    .await;
    assert_eq!(channel.body["error"]["code"], "consent.invalid_channel");

    // un modulo con più caselle in una chiamata, col documento firmato e una nota: tutto o niente
    let kind = ok(call(&ctx, &c, "POST", "/api/document-types", Some(json!({"code": "modulo-privacy",
        "name": "Modulo privacy", "has_expiry": false, "privacy_class": "common", "reminder_days": [], "active": true}))).await)["id"].clone();
    let doc = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{who}/documents"),
        Some(json!({"document_type_id": kind})),
    )
    .await)["id"]
        .clone();
    let other = person(&ctx, &c, json!({"first_name": "Ada", "last_name": "Prato"})).await;
    let batch = |document: &Value, second: &str| {
        json!({"given_on": last_month, "channel": "online_external", "document_id": document, "note": " dal sito ",
            "consents": [{"notice_id": notices[1], "granted": true}, {"notice_id": second, "granted": false}]})
    };
    let batch_path = format!("/api/persons/{who}/consents/batch");
    let wrong = call(
        &ctx,
        &c,
        "POST",
        &batch_path,
        Some(batch(&doc, "00000000-0000-0000-0000-000000000000")),
    )
    .await;
    assert_eq!(wrong.status, 404, "{}", wrong.body);
    let foreign = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{other}/consents/batch"),
        Some(batch(&doc, &notices[0])),
    )
    .await;
    assert_eq!(foreign.body["error"]["code"], "consent.invalid_document");
    let before = consents(&ctx, &c, &who).await;
    let marketing = before
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["kind"] == "marketing")
        .unwrap();
    assert_eq!(
        marketing["history"].as_array().unwrap().len(),
        1,
        "niente a metà"
    );
    assert_eq!(
        call(
            &ctx,
            &c,
            "POST",
            &batch_path,
            Some(batch(&doc, &notices[0]))
        )
        .await
        .status,
        204
    );
    let all = consents(&ctx, &c, &who).await;
    let marketing = all
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["kind"] == "marketing")
        .unwrap();
    assert_eq!(marketing["status"], "granted");
    let act = marketing["history"].as_array().unwrap().last().unwrap();
    assert_eq!(act["channel"], "online_external");
    assert_eq!(act["document_id"], doc);
    assert_eq!(act["note"], "dal sito");
    for channel in ["email", "import"] {
        assert_eq!(
            call(
                &ctx,
                &c,
                "POST",
                &path,
                Some(act_json(&notices[1], channel))
            )
            .await
            .status,
            204
        );
    }

    // in query_data l'ultimo atto di ogni persona e tipo
    let rows = ok(call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/queries/preview?q={}",
            "consents%3F%24select%3Dperson%2FlastName%2Cstatus%2Cchannel%26%24filter%3Dkind%20eq%20%27marketing%27"
        ),
        None,
    )
    .await);
    assert_eq!(rows["total"], 1, "{rows}");
    assert_eq!(
        rows["rows"][0],
        json!(["Prato", "Dato", "Da un altro gestionale"])
    );
}

fn act_json(notice: &str, channel: &str) -> Value {
    json!({"notice_id": notice, "granted": true, "channel": channel})
}

/// Le informative pubbliche: un indirizzo scelto per entità e tipo mostra la versione in vigore e
/// le precedenti, mai le bozze, ed è elencato nella pagina trasparenza; l'indirizzo è unico.
#[laravel::test]
async fn informative_pubbliche(app: laravel::Application) {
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
            json!({"code": "pubbliche", "name": "Pubbliche", "legal_form": "aps",
            "tax_code": "01234567897", "fiscal_year_start_month": 1}),
        ),
    )
    .await)["id"]
        .clone();
    let notice = |version: &str| {
        json!({"legal_entity_id": entity, "kind": "privacy", "version": version, "locale": "it",
            "title": format!("Privacy {version}"), "body": format!("Testo {version}"),
            "guardian_signature_rule": "one"})
    };
    for version in ["1", "2"] {
        let id = ok(call(&ctx, &c, "POST", "/api/notices", Some(notice(version))).await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/notices/{id}/publication"),
            None,
        )
        .await);
    }
    // una bozza non si vede
    ok(call(&ctx, &c, "POST", "/api/notices", Some(notice("3"))).await);

    let set = async |kind: &str, slug: Value| {
        call(
            &ctx,
            &c,
            "PUT",
            "/api/notice-pages",
            Some(json!({"legal_entity_id": entity, "kind": kind, "slug": slug})),
        )
        .await
    };
    assert_eq!(
        set("privacy", json!("Privacy soci")).await.body["error"]["code"],
        "notice_page.invalid"
    );
    assert_eq!(set("privacy", json!("privacy-soci")).await.status, 204);
    assert_eq!(
        set("images", json!("privacy-soci")).await.body["error"]["code"],
        "notice_page.slug_taken"
    );

    let public = async |query: &str| {
        send(
            &ctx.app,
            "GET",
            &ctx.a,
            &format!("/api/public/notices/privacy-soci{query}"),
            None,
            None,
        )
        .await
    };
    let page = public("").await;
    assert_eq!(page.status, 200, "{}", page.body);
    assert_eq!(page.body["version"], "2");
    assert_eq!(page.body["body"], "<p>Testo 2</p>");
    assert_eq!(page.body["entity"], "Pubbliche");
    let versions: Vec<&str> = page.body["versions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["version"].as_str().unwrap())
        .collect();
    assert_eq!(versions, ["2", "1"]);
    let old = public("?version=1").await;
    assert_eq!(old.body["title"], "Privacy 1");
    assert!(old.body["retired_at"].is_string());
    assert_eq!(public("?version=3").await.status, 404);

    let tr = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/public/transparency",
        None,
        None,
    )
    .await;
    let listed = tr.body["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "Pubbliche")
        .unwrap()["notices"]
        .clone();
    assert_eq!(
        listed,
        json!([{"slug": "privacy-soci", "title": "Privacy 2"}])
    );

    assert!(
        tr.body["years"]
            .as_array()
            .unwrap()
            .contains(&tr.body["year"])
    );

    // la correzione di una pubblicata: bozza con la versione dopo, sostituzioni, email da confermare
    let published = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/notices?legal_entity_id={}", entity.as_str().unwrap()),
        None,
    )
    .await)
    .as_array()
    .unwrap()
    .iter()
    .find(|n| n["version"] == "2")
    .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // la 3 c'è già in bozza: la copia diventa la 4
    let draft = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/notices/{published}/draft"),
        None,
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let amend = async |body: Value| {
        call(
            &ctx,
            &c,
            "PATCH",
            &format!("/api/notices/{draft}"),
            Some(body),
        )
        .await
    };
    let missing = amend(json!({"replacements": [{"old": "nessuno", "new": "x"}]})).await;
    assert_eq!(missing.body["error"]["code"], "notice.replacement_invalid");
    assert_eq!(missing.body["error"]["detail"], "nessuno");
    assert_eq!(
        amend(json!({"replacements": [{"old": "Testo 2", "new": "Scrivi a dpo@altrove.it"}]}))
            .await
            .status,
        204
    );
    let notices = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/notices?legal_entity_id={}", entity.as_str().unwrap()),
        None,
    )
    .await);
    let copy = notices
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == draft.as_str())
        .unwrap();
    assert_eq!(copy["version"], "4");
    assert_eq!(copy["body"], "<p>Scrivi a dpo@altrove.it</p>");
    let publish = format!("/api/notices/{draft}/publication");
    let asked = call(&ctx, &c, "POST", &publish, None).await;
    assert_eq!(asked.body["error"]["code"], "notice.foreign_email");
    assert_eq!(asked.body["error"]["detail"], "dpo@altrove.it");
    assert_eq!(
        call(
            &ctx,
            &c,
            "POST",
            &format!("{publish}?accept_emails=true"),
            None
        )
        .await
        .status,
        204
    );
    assert_eq!(
        amend(json!({"title": "x"})).await.body["error"]["code"],
        "notice.published"
    );

    // l'ordine nella trasparenza è quello scelto
    let images = ok(call(&ctx, &c, "POST", "/api/notices", Some(json!({"legal_entity_id": entity, "kind": "images",
        "version": "1", "locale": "it", "title": "Foto", "body": "Testo", "guardian_signature_rule": "one"}))).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/notices/{images}/publication"),
        None,
    )
    .await);
    assert_eq!(set("images", json!("foto")).await.status, 204);
    let order = async || {
        send(
            &ctx.app,
            "GET",
            &ctx.a,
            "/api/public/transparency",
            None,
            None,
        )
        .await
        .body["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["name"] == "Pubbliche")
            .unwrap()["notices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["slug"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        order().await,
        ["foto", "privacy-soci"],
        "a pari posizione per titolo"
    );
    let moved = call(
        &ctx,
        &c,
        "PUT",
        "/api/notice-pages",
        Some(json!({"legal_entity_id": entity, "kind": "images", "slug": "foto", "position": 5})),
    )
    .await;
    assert_eq!(moved.status, 204);
    assert_eq!(order().await, ["privacy-soci", "foto"]);

    // tolta, non c'è più
    assert_eq!(set("privacy", Value::Null).await.status, 204);
    assert_eq!(public("").await.status, 404);
}

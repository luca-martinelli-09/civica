//! Configurazione in YAML: quella di un ente importata in un ente vuoto è identica; un file con
//! un errore non applica nulla; le rimozioni restano proposte; i permessi delicati vogliono una
//! conferma; l'import applicato vuole la verifica in due passaggi; ogni tabella con un codice ha
//! la sua sezione.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::common::{Ctx, login, send, setup};
use app::config_io::TABLES;
use axum::http::StatusCode;
use serde_json::{Value, json};
use totp_rs::{Algorithm, Secret, TOTP};

fn code_at(secret: &str, offset_steps: u64) -> String {
    let secret = Secret::Encoded(secret.to_owned()).to_bytes().unwrap();
    let totp = TOTP::new(Algorithm::SHA1, 6, 1, 30, secret, None, "x".into()).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    totp.generate(now + offset_steps * 30)
}

async fn call(
    ctx: &Ctx,
    slug: &str,
    cookie: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, method, slug, path, Some(cookie), body).await
}

/// Il file senza la data di esportazione, per confrontare due enti.
fn sections(yaml: &[u8]) -> Value {
    let mut doc: Value = serde_norway::from_slice(yaml).unwrap();
    doc.as_object_mut().unwrap().remove("exported_at");
    doc
}

#[laravel::test]
async fn esporta_importa_identico(app: laravel::Application) {
    let ctx = setup(&app).await;
    let a = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let b = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let post = |path: &'static str, body: Value| {
        let a = a.clone();
        let ctx = &ctx;
        async move {
            let r = call(ctx, &ctx.a, &a, "POST", path, Some(body)).await;
            assert!(r.status.is_success(), "{path}: {} {}", r.status, r.body);
            r
        }
    };

    // ── configurazione dell'ente A ──
    let entity = post("/api/legal-entities", json!({"code": "banda", "name": "Banda APS", "legal_form": "aps",
        "tax_code": "01234567897", "fiscal_year_start_month": 9, "registrations": [{"registry": "runts", "number": "42"}]})).await;
    let entity = entity.body["id"].as_str().unwrap().to_owned();
    call(
        &ctx,
        &ctx.a,
        &a,
        "PUT",
        &format!("/api/legal-entities/{entity}/branding"),
        Some(json!({"primary_color": "#0b5394", "secondary_color": "#6b655c"})),
    )
    .await;
    let ut = post(
        "/api/unit-types",
        json!({"code": "scuola", "name": "Scuola di musica", "modules": []}),
    )
    .await;
    let unit = post(
        "/api/units",
        json!({"code": "scuola-allegro", "name": "Scuola Allegro", "legal_entity_id": entity,
        "unit_type_id": ut.body["id"], "active": true}),
    )
    .await;
    call(
        &ctx,
        &ctx.a,
        &a,
        "PUT",
        "/api/terms",
        Some(json!({"section_id": unit.body["id"], "term": "participant",
        "singular": "Allievo", "plural": "Allievi"})),
    )
    .await;
    let list = post("/api/option-lists", json!({"code": "strumenti", "name": "Strumenti",
        "items": [{"code": "tromba", "label": "Tromba"}, {"code": "clarinetto", "label": "Clarinetto"}]})).await;
    let group = post(
        "/api/custom-field-groups",
        json!({"code": "musica", "name": "Musica"}),
    )
    .await;
    post(
        "/api/custom-fields",
        json!({"group_id": group.body["id"], "key": "strumento", "label": "Strumento",
        "type": "choice", "option_list_id": list.body["id"], "privacy_class": "common"}),
    )
    .await;
    post(
        "/api/document-types",
        json!({"code": "certificato-medico", "name": "Certificato medico", "has_expiry": true,
        "privacy_class": "special", "reminder_days": [30], "active": true}),
    )
    .await;
    post(
        "/api/relationship-types",
        json!({"code": "maestro", "name": "Maestro", "min_age": 18, "active": true}),
    )
    .await;
    post(
        "/api/relation-types",
        json!({"code": "patrocina", "name": "Patrocina", "target": "organization", "source": "organization", "active": true}),
    )
    .await;
    post("/api/roles", json!({"key": "segreteria", "name": "Segreteria", "permissions": ["person.read", "person.write", "health_data.read"]})).await;
    let lezione = post(
        "/api/offer-types",
        json!({"code": "lezione", "name": "Lezione", "delivery": "individual"}),
    )
    .await;
    // requisiti del tipo e un'offerta con opzioni dipendenti e requisiti propri
    call(&ctx, &ctx.a, &a, "PUT", &format!("/api/offer-types/{}/requirements", lezione.body["id"].as_str().unwrap()),
        Some(json!({"requirements": [{"code": "eta", "name": "Dai 6 anni", "condition": {"field": "person.age", "op": "gte", "value": 6}}]}))).await;
    let offer = post("/api/offers", json!({"code": "chitarra-2027", "name": "Chitarra 2027", "offer_type_id": lezione.body["id"],
        "section_id": unit.body["id"], "capacity": 12, "status": "published",
        "enrollment_windows": [{"from": "2027-06-01T00:00:00Z", "to": "2027-09-30T00:00:00Z"}]})).await;
    let offer = offer.body["id"].as_str().unwrap().to_owned();
    let saved = call(&ctx, &ctx.a, &a, "PUT", &format!("/api/offers/{offer}/options"), Some(json!({"options": [
        {"code": "durata", "label": "Durata", "min_choices": 1, "max_choices": 1, "choices": [
            {"code": "30", "label": "30 minuti"}, {"code": "45", "label": "45 minuti", "price_cents": 8000, "capacity": 4}]},
        {"code": "giorno", "label": "Giorno", "min_choices": 1, "max_choices": 1, "per_choice_of": "durata", "choices": [
            {"code": "lun-30", "label": "Lunedì", "parent": "30"}, {"code": "mar-45", "label": "Martedì", "parent": "45"}]}]}))).await;
    assert!(saved.status.is_success(), "{}", saved.body);
    call(&ctx, &ctx.a, &a, "PUT", &format!("/api/offers/{offer}/requirements"), Some(json!({"requirements": [
        {"code": "socio", "name": "Socio in regola", "condition": {"field": "person.is_member", "op": "eq", "value": true},
         "severity": "approval"}]}))).await;
    post(
        "/api/consistency-checks",
        json!({"code": "minori", "name": "Minori", "condition":
        {"field": "person.age", "op": "lt", "value": {"param": "eta"}}, "params": {"eta": 18}}),
    )
    .await;
    call(&ctx, &ctx.a, &a, "POST", "/api/document-templates/lettera/versions",
        Some(json!({"name": "Lettera", "paper": "a4", "html": "{{ letterhead }}<p>Ciao {{ person.first_name }}</p>"}))).await;
    let socio = post("/api/membership-types", json!({"legal_entity_id": entity, "code": "socio", "name": "Socio",
        "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "rollover_day": "10-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": "board_resolution"})).await;
    let rules = call(&ctx, &ctx.a, &a, "PUT", &format!("/api/legal-entities/{entity}/membership-status-rules"),
        Some(json!({"preview": false, "rules": [
            {"code": "current", "label": "In regola", "start_anchor": "period_start", "end_anchor": "period_end",
             "counts_as_member": true, "sort": 1},
            {"membership_type_id": socio.body["id"], "code": "grace", "label": "Tolleranza", "start_anchor": "period_end",
             "end_anchor": "period_end", "end_offset": {"months": 5, "days": 0}, "sort": 2}]}))).await;
    assert!(rules.status.is_success(), "{}", rules.body);
    post(
        "/api/persons",
        json!({"first_name": "Mario", "last_name": "Segreto"}),
    )
    .await;
    // un tipo di consenso dell'ente e uno di sempre rinominato
    post(
        "/api/consent-kinds",
        json!({"code": "giornali", "name": "Foto sui giornali locali", "required": true}),
    )
    .await;
    let renamed = call(
        &ctx,
        &ctx.a,
        &a,
        "PUT",
        "/api/consent-kinds/images",
        Some(json!({"name": "Foto e video", "required": true, "archived": false})),
    )
    .await;
    assert_eq!(renamed.status, StatusCode::NO_CONTENT, "{}", renamed.body);
    // un'informativa in vigore di un tipo poi archiviato: resta nel file
    let notice = post(
        "/api/notices",
        json!({"legal_entity_id": entity, "kind": "giornali", "version": "1", "locale": "it",
            "title": "Giornali", "body": "Foto sui giornali.",
            "self_consent_age": 14, "guardian_signature_rule": "one"}),
    )
    .await;
    let published = call(
        &ctx,
        &ctx.a,
        &a,
        "POST",
        &format!(
            "/api/notices/{}/publication",
            notice.body["id"].as_str().unwrap()
        ),
        None,
    )
    .await;
    assert_eq!(
        published.status,
        StatusCode::NO_CONTENT,
        "{}",
        published.body
    );
    let archived = call(
        &ctx,
        &ctx.a,
        &a,
        "PUT",
        "/api/consent-kinds/giornali",
        Some(json!({"name": "Foto sui giornali locali", "required": true, "archived": true})),
    )
    .await;
    assert_eq!(archived.status, StatusCode::NO_CONTENT, "{}", archived.body);

    let exported = call(&ctx, &ctx.a, &a, "GET", "/api/config/export", None).await;
    assert_eq!(exported.status, StatusCode::OK);
    let yaml = String::from_utf8(exported.raw.clone()).unwrap();
    assert!(!yaml.contains("Segreto"), "niente dati delle persone");
    assert!(yaml.contains("source: organization"), "{yaml}");
    assert!(
        yaml.contains("tromba") && yaml.contains("runts") && yaml.contains("5 mons"),
        "{yaml}"
    );

    // ── ente B, vuoto: prova a vuoto, poi applicazione ──
    let import = |mode: &str, code: Option<String>, confirm: Vec<&str>, yaml: &str| json!({"yaml": yaml, "mode": mode, "code": code, "confirm": confirm});
    let dry = call(
        &ctx,
        &ctx.b,
        &b,
        "POST",
        "/api/config/import",
        Some(import("dry_run", None, vec![], &yaml)),
    )
    .await;
    assert_eq!(dry.status, StatusCode::OK, "{}", dry.body);
    let entities = dry.body["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["section"] == "legal_entities")
        .unwrap()
        .clone();
    assert_eq!(entities["added"], json!(["banda"]));
    let after_dry = call(&ctx, &ctx.b, &b, "GET", "/api/structure", None).await;
    assert_eq!(
        after_dry.body["legal_entities"],
        json!([]),
        "la prova a vuoto non scrive"
    );

    let no_code = call(
        &ctx,
        &ctx.b,
        &b,
        "POST",
        "/api/config/import",
        Some(import("apply", None, vec![], &yaml)),
    )
    .await;
    assert_eq!(
        no_code.body["error"]["code"],
        "auth.two_factor_setup_required"
    );
    let secret = call(&ctx, &ctx.b, &b, "POST", "/api/auth/2fa/setup", None)
        .await
        .body["secret"]
        .as_str()
        .unwrap()
        .to_owned();
    let enabled = call(
        &ctx,
        &ctx.b,
        &b,
        "POST",
        "/api/auth/2fa/activation",
        Some(json!({"code": code_at(&secret, 0)})),
    )
    .await;
    assert_eq!(enabled.status, StatusCode::OK, "{}", enabled.body);
    // un codice dell'app vale una volta ogni 30 secondi: qui si usano i codici di recupero
    let recovery: Vec<String> =
        serde_json::from_value(enabled.body["recovery_codes"].clone()).unwrap();
    let wrong = call(
        &ctx,
        &ctx.b,
        &b,
        "POST",
        "/api/config/import",
        Some(import("apply", Some("000000".into()), vec![], &yaml)),
    )
    .await;
    assert_eq!(wrong.body["error"]["code"], "auth.invalid_code");

    // un file con un errore non applica nulla
    let broken = yaml.replace("unit_type: scuola", "unit_type: inesistente");
    let failed = call(
        &ctx,
        &ctx.b,
        &b,
        "POST",
        "/api/config/import",
        Some(import("apply", Some(recovery[0].clone()), vec![], &broken)),
    )
    .await;
    assert_eq!(
        failed.body["error"]["code"], "config.invalid",
        "{}",
        failed.body
    );
    assert!(
        failed.body["error"]["detail"]
            .as_str()
            .unwrap()
            .contains("unit_type")
    );
    let after_fail = call(&ctx, &ctx.b, &b, "GET", "/api/structure", None).await;
    assert_eq!(
        after_fail.body["legal_entities"],
        json!([]),
        "tutto o niente"
    );

    // senza conferma il permesso sanitario resta in sospeso
    // il codice è servito al tentativo fallito e non vale più
    let reused = call(
        &ctx,
        &ctx.b,
        &b,
        "POST",
        "/api/config/import",
        Some(import("apply", Some(recovery[0].clone()), vec![], &yaml)),
    )
    .await;
    assert_eq!(reused.body["error"]["code"], "auth.invalid_code");
    let applied = call(
        &ctx,
        &ctx.b,
        &b,
        "POST",
        "/api/config/import",
        Some(import("apply", Some(recovery[1].clone()), vec![], &yaml)),
    )
    .await;
    assert_eq!(applied.status, StatusCode::OK, "{}", applied.body);
    assert_eq!(
        applied.body["pending_permissions"],
        json!(["segreteria:health_data.read"])
    );
    let kinds = call(&ctx, &ctx.b, &b, "GET", "/api/consent-kinds", None).await;
    let kind = |code: &str| {
        kinds
            .body
            .as_array()
            .unwrap()
            .iter()
            .find(|k| k["code"] == code)
            .unwrap()
            .clone()
    };
    assert_eq!(kind("giornali")["name"], "Foto sui giornali locali");
    assert_eq!(kind("giornali")["required"], true);
    assert_eq!(kind("giornali")["archived"], true);
    assert_eq!(kind("images")["name"], "Foto e video");
    let notices_b = call(&ctx, &ctx.b, &b, "GET", "/api/notices", None).await;
    assert!(
        notices_b
            .body
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["kind"] == "giornali"
                && n["published_at"].is_string()
                && n["retired_at"].is_null()),
        "{}",
        notices_b.body
    );
    // il file dell'ente A si reimporta nell'ente A stesso
    let own = call(
        &ctx,
        &ctx.a,
        &a,
        "POST",
        "/api/config/import",
        Some(import("dry_run", None, vec![], &yaml)),
    )
    .await;
    assert_eq!(own.status, StatusCode::OK, "{}", own.body);

    let exported_b = call(&ctx, &ctx.b, &b, "GET", "/api/config/export", None).await;
    let (mut left, right) = (sections(&exported.raw), sections(&exported_b.raw));
    // l'unica differenza è il permesso non confermato
    let roles = left["roles"][0]["permissions"].as_array_mut().unwrap();
    roles.retain(|p| p != "health_data.read");
    assert_eq!(left, right);

    // rimozioni solo proposte: un file senza il tipo di offerta non lo toglie
    let mut smaller = sections(&exported.raw);
    smaller["offer_types"] = json!([]);
    let smaller = serde_norway::to_string(&smaller).unwrap();
    let dry = call(
        &ctx,
        &ctx.b,
        &b,
        "POST",
        "/api/config/import",
        Some(import("dry_run", None, vec![], &smaller)),
    )
    .await;
    let offer_types = dry.body["sections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["section"] == "offer_types")
        .unwrap()
        .clone();
    assert_eq!(offer_types["removed"], json!(["lezione"]));

    // sezioni sconosciute ed esempi
    let extra = format!("{yaml}\nexamples:\n  - nota: solo un esempio\n");
    let dry = call(
        &ctx,
        &ctx.b,
        &b,
        "POST",
        "/api/config/import",
        Some(import("dry_run", None, vec![], &extra)),
    )
    .await;
    assert_eq!(dry.body["ignored"], json!(["examples"]));
    let unknown = call(
        &ctx,
        &ctx.b,
        &b,
        "POST",
        "/api/config/import",
        Some(import(
            "dry_run",
            None,
            vec![],
            "format_version: '1'\nformat: 3\nwebhooks_segreti: []\n",
        )),
    )
    .await;
    assert_eq!(unknown.body["error"]["code"], "config.invalid");
}

/// Ogni tabella con un codice stabile (`code` o `key`) ha la sua sezione YAML.
#[laravel::test]
async fn ogni_tabella_di_configurazione_ha_la_sua_sezione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let tables: Vec<String> = sqlx::query_scalar(
        "select distinct table_name::text from information_schema.columns
         where table_schema = 'public' and column_name in ('code', 'key')",
    )
    .fetch_all(&ctx.owner)
    .await
    .unwrap();
    // tabelle con un codice che sono dati, non configurazione
    const DATA: &[&str] = &[
        "booking",
        "booking_pass",
        "checkin_list",
        "asset",
        "inventory_check",
        // cache e lucchetti di Laravel (scheduler)
        "cache",
        "cache_locks",
        // le chiavi contro i doppioni delle scritture in blocco dell'MCP
        "mcp_call_key",
    ];
    let missing: Vec<&String> = tables
        .iter()
        .filter(|t| !TABLES.contains(&t.as_str()) && !DATA.contains(&t.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "tabelle senza sezione YAML: {missing:?}"
    );
}

/// Un file di configurazione senza `format`, o con un altro valore, è di prima dei tipi nuovi
/// (istanti con fuso, intervalli): si rifiuta, e l'ente resta com'era.
#[laravel::test]
async fn un_file_di_formato_vecchio_non_si_importa(app: laravel::Application) {
    let ctx = setup(&app).await;
    let a = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let exported = call(&ctx, &ctx.a, &a, "GET", "/api/config/export", None).await;
    let current = String::from_utf8(exported.raw.clone()).unwrap();
    assert_eq!(sections(current.as_bytes())["format"], json!(3));
    let before = sections(
        &call(&ctx, &ctx.a, &a, "GET", "/api/config/export", None)
            .await
            .raw,
    );
    let mut old: Value = serde_norway::from_str(&current).unwrap();
    old.as_object_mut().unwrap().remove("format");
    let without = serde_norway::to_string(&old).unwrap();
    old["format"] = json!(1);
    let other = serde_norway::to_string(&old).unwrap();
    for yaml in [without, other] {
        let r = call(
            &ctx,
            &ctx.a,
            &a,
            "POST",
            "/api/config/import",
            Some(json!({"yaml": yaml, "mode": "dry_run", "code": null, "confirm": []})),
        )
        .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.body);
        assert_eq!(r.body["error"]["code"], "config.format_obsolete");
    }
    let after = sections(
        &call(&ctx, &ctx.a, &a, "GET", "/api/config/export", None)
            .await
            .raw,
    );
    assert_eq!(before, after, "l'ente non cambia");
}

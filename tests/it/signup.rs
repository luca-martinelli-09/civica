//! La registrazione delle famiglie a step: il flusso scelto dall'ente, i dati controllati subito e
//! scritti sulla scheda solo quando la persona apre il link e sceglie la password.

use crate::common::{Ctx, Resp, login, send, setup};
use crate::families::{accept, last_link};
use crate::offers::{call, ok};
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

async fn turn_on(ctx: &Ctx, c: &str) {
    let body = Some(json!({"enabled": true}));
    ok(call(ctx, c, "PUT", "/api/tenant/family-signup", body).await);
}

async fn save_flow(ctx: &Ctx, c: &str, flow: Value) -> Resp {
    let body = Some(json!({ "flow": flow }));
    call(ctx, c, "PUT", "/api/tenant/family-signup/flow", body).await
}

async fn public(ctx: &Ctx, method: &str, path: &str, body: Option<Value>) -> Resp {
    send(&ctx.app, method, &ctx.a, path, None, body).await
}

async fn signup(ctx: &Ctx, body: Value) -> Resp {
    public(ctx, "POST", "/api/public/family-signup", Some(body)).await
}

fn code(r: &Resp) -> &str {
    r.body["error"]["code"].as_str().unwrap_or_default()
}

/// Due campi comuni e uno particolare; restituisce la definizione di `taglia`.
async fn fields(ctx: &Ctx, c: &str) -> Value {
    let group = ok(call(
        ctx,
        c,
        "POST",
        "/api/custom-field-groups",
        Some(json!({"code": "extra", "name": "Extra", "entity": "person"})),
    )
    .await)["id"]
        .clone();
    let field = |key: &str, class: &str| {
        json!({"group_id": group, "key": key, "label": key, "type": "text",
        "privacy_class": class, "read_roles": ["admin"]})
    };
    for (key, class) in [
        ("taglia", "common"),
        ("note_mensa", "common"),
        ("allergie", "special"),
    ] {
        ok(call(
            ctx,
            c,
            "POST",
            "/api/custom-fields",
            Some(field(key, class)),
        )
        .await);
    }
    field("taglia", "common")
}

/// Un'informativa pubblicata del tipo dato.
async fn notice(ctx: &Ctx, c: &str, entity: &Value, kind: &str, version: &str) -> String {
    let id = ok(call(
        ctx,
        c,
        "POST",
        "/api/notices",
        Some(
            json!({"legal_entity_id": entity, "kind": kind, "version": version, "locale": "it",
            "title": format!("Testo {kind}"), "body": "Come trattiamo i dati.",
            "guardian_signature_rule": "one"}),
        ),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let path = format!("/api/notices/{id}/publication");
    ok(call(ctx, c, "POST", &path, None).await);
    id
}

async fn entity(ctx: &Ctx, c: &str) -> Value {
    ok(call(
        ctx,
        c,
        "POST",
        "/api/legal-entities",
        Some(
            json!({"code": "banda", "name": "Banda", "legal_form": "aps",
            "tax_code": "01234567897", "fiscal_year_start_month": 1}),
        ),
    )
    .await)["id"]
        .clone()
}

fn field(name: &str, required: bool) -> Value {
    json!({"type": "field", "field": name, "required": required})
}

fn who() -> Value {
    json!({"id": "a", "title": "Chi sei",
        "items": [field("first_name", false), field("last_name", true), field("email", true)]})
}

fn flow(items: &[Value]) -> Value {
    json!({"steps": [who(), {"id": "b", "title": "Altro", "items": items}]})
}

/// Le richieste in attesa dell'ente `a`.
async fn waiting(ctx: &Ctx) -> Vec<Vec<u8>> {
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        sql::query("select payload_enc from family_signup_request")
            .scalar_all::<Vec<u8>>()
            .await
    })
    .await
    .unwrap()
}

#[laravel::test]
async fn l_ente_compone_il_flusso(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    fields(&ctx, &c).await;

    let before = ok(call(&ctx, &c, "GET", "/api/tenant/family-signup", None).await);
    assert_eq!(before["customized"], false);
    assert_eq!(before["enabled"], false);
    assert_eq!(before["flow"]["steps"].as_array().unwrap().len(), 3);
    assert_eq!(before["custom_fields"][0]["group"], "Extra");
    let privacy = &before["consent_kinds"][0];
    assert_eq!(
        (privacy["code"].as_str(), privacy["in_force"].as_bool()),
        (Some("privacy"), Some(false))
    );

    let good = flow(&[
        field("tax_code", false),
        json!({"type": "custom", "key": "taglia", "required": true}),
        json!({"type": "consent", "kind": "privacy", "required": false}),
        json!({"type": "text", "title": " ", "body": " Porta la tessera.\nGrazie. "}),
    ]);
    ok(save_flow(&ctx, &c, good).await);
    let saved = ok(call(&ctx, &c, "GET", "/api/tenant/family-signup", None).await);
    assert_eq!(saved["customized"], true);
    assert_eq!(
        saved["flow"]["steps"][0]["items"][0]["required"], true,
        "il nome è sempre obbligatorio"
    );
    assert_eq!(
        saved["flow"]["steps"][1]["items"][3],
        json!({"type": "text", "title": null, "body": "Porta la tessera.\nGrazie."})
    );

    // un tipo archiviato non si aggiunge più
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/consent-kinds/images",
        Some(json!({"name": null, "required": false, "archived": true})),
    )
    .await);
    let no_email = json!({"steps": [{"id": "a", "title": "Chi sei",
        "items": [field("first_name", true), field("last_name", true)]}]});
    let empty_step = json!({"steps": [who(), {"id": "b", "title": "Vuoto", "items": []}]});
    let same_id =
        json!({"steps": [who(), {"id": "a", "title": "Altro", "items": [field("sex", true)]}]});
    let no_title =
        json!({"steps": [who(), {"id": "b", "title": " ", "items": [field("sex", true)]}]});
    let many = json!({"steps": (0..9).map(|n| json!({"id": n.to_string(), "title": "x",
        "items": [{"type": "text", "body": "x"}]})).collect::<Vec<_>>()});
    for (what, bad) in [
        ("manca l'email", no_email),
        ("step vuoto", empty_step),
        ("stesso id", same_id),
        ("senza titolo", no_title),
        ("troppi step", many),
        ("nessuno step", json!({"steps": []})),
        ("doppione", flow(&[field("email", true)])),
        ("campo sconosciuto", flow(&[field("iban", true)])),
        (
            "chiave inesistente",
            flow(&[json!({"type": "custom", "key": "boh", "required": true})]),
        ),
        (
            "tipo archiviato",
            flow(&[json!({"type": "consent", "kind": "images", "required": true})]),
        ),
        ("testo vuoto", flow(&[json!({"type": "text", "body": " "})])),
        (
            "testo lungo",
            flow(&[json!({"type": "text", "body": "x".repeat(4001)})]),
        ),
    ] {
        let r = save_flow(&ctx, &c, bad).await;
        assert_eq!(r.status, 400, "{what}: {}", r.body);
        assert_eq!(code(&r), "signup_flow.invalid", "{what}");
        assert!(r.body["error"]["detail"].is_string(), "{what}");
    }

    // `null` torna al predefinito
    ok(save_flow(&ctx, &c, Value::Null).await);
    let back = ok(call(&ctx, &c, "GET", "/api/tenant/family-signup", None).await);
    assert_eq!(back["customized"], false);

    // chi non gestisce la struttura non lo vede né lo cambia
    turn_on(&ctx, &c).await;
    ok(save_flow(&ctx, &c, json!({"steps": [who()]})).await);
    let me = json!({"first_name": "Giulia", "last_name": "Rinaldi", "email": "giulia@example.org"});
    assert_eq!(signup(&ctx, me).await.status, 204);
    let giulia = accept(&ctx, &last_link(&ctx, "giulia@example.org").await.unwrap()).await;
    let r = call(&ctx, &giulia, "GET", "/api/tenant/family-signup", None).await;
    assert_eq!(r.status, 403);
    assert_eq!(save_flow(&ctx, &giulia, Value::Null).await.status, 403);
}

#[laravel::test]
async fn il_flusso_pubblico_mostra_solo_cio_che_c_e(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    let spenta = [
        public(&ctx, "GET", "/api/public/family-signup", None).await,
        public(&ctx, "GET", "/api/public/places?q=vero", None).await,
        public(
            &ctx,
            "POST",
            "/api/public/tax-code",
            Some(json!({"first_name": "A", "last_name": "B"})),
        )
        .await,
    ];
    assert!(spenta.iter().all(|r| r.status == 404), "spenta: non c'è");
    turn_on(&ctx, &c).await;

    // senza informative lo step dei consensi è vuoto e sparisce
    let shown = ok(public(&ctx, "GET", "/api/public/family-signup", None).await);
    let ids = |v: &Value| -> Vec<String> {
        let steps = v["steps"].as_array().unwrap();
        steps
            .iter()
            .map(|s| s["id"].as_str().unwrap().into())
            .collect()
    };
    assert_eq!(ids(&shown), ["who", "data"]);

    let banda = entity(&ctx, &c).await;
    let privacy = notice(&ctx, &c, &banda, "privacy", "1").await;
    let mut taglia = fields(&ctx, &c).await;
    let shown = ok(public(&ctx, "GET", "/api/public/family-signup", None).await);
    assert_eq!(ids(&shown), ["who", "data", "consents"]);
    let consents = shown["steps"][2]["items"].as_array().unwrap();
    assert_eq!(consents.len(), 1, "il regolamento non ha un'informativa");
    assert_eq!(
        consents[0]["notices"],
        json!([{"id": privacy, "title": "Testo privacy", "body": "<p>Come trattiamo i dati.</p>",
            "version": "1", "entity_name": "Banda"}])
    );

    // dei campi obbligatori il predefinito mostra solo quelli che il portale fa già compilare
    let catalog = ok(call(&ctx, &c, "GET", "/api/custom-fields", None).await);
    let group = catalog[0]["id"].clone();
    for (key, portal) in [("interno", "hidden"), ("patente", "edit")] {
        let body = json!({"group_id": group, "key": key, "label": key, "type": "text",
            "required": true, "portal": portal, "privacy_class": "common", "read_roles": ["admin"]});
        ok(call(&ctx, &c, "POST", "/api/custom-fields", Some(body)).await);
    }
    let shown = ok(public(&ctx, "GET", "/api/public/family-signup", None).await);
    let keys: Vec<&Value> = shown["steps"][1]["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["type"] == "custom")
        .map(|i| &i["definition"]["key"])
        .collect();
    assert_eq!(keys, [&json!("patente")]);

    // il consenso obbligatorio per l'ente lo è anche se il flusso dice di no; un campo spento dopo
    // il salvataggio non compare più
    let chosen = flow(&[
        json!({"type": "custom", "key": "taglia", "required": true}),
        json!({"type": "consent", "kind": "privacy", "required": false}),
    ]);
    ok(save_flow(&ctx, &c, chosen).await);
    let shown = ok(public(&ctx, "GET", "/api/public/family-signup", None).await);
    let items = &shown["steps"][1]["items"];
    assert_eq!(items[0]["definition"]["label"], "taglia");
    assert_eq!(items[0]["definition"]["required"], true);
    assert_eq!(items[1]["required"], true);

    let catalog = ok(call(&ctx, &c, "GET", "/api/custom-fields", None).await);
    let id = catalog[0]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["key"] == "taglia")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    taglia["active"] = json!(false);
    let path = format!("/api/custom-fields/{id}");
    ok(call(&ctx, &c, "PUT", &path, Some(taglia)).await);
    let shown = ok(public(&ctx, "GET", "/api/public/family-signup", None).await);
    assert_eq!(shown["steps"][1]["items"].as_array().unwrap().len(), 1);

    // comuni e codice fiscale senza accesso
    let places = ok(public(&ctx, "GET", "/api/public/places?q=veron", None).await);
    assert!(places.as_array().unwrap().contains(&json!("Verona (VR)")));
    let computed = ok(public(
        &ctx,
        "POST",
        "/api/public/tax-code",
        Some(
            json!({"first_name": "Laura", "last_name": "Bianchi", "birth_date": "1985-03-12",
            "sex": "F", "birth_place": "Verona"}),
        ),
    )
    .await);
    assert_eq!(computed["tax_code"].as_str().unwrap().len(), 16);
}

#[laravel::test]
async fn i_dati_si_controllano_subito(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    turn_on(&ctx, &c).await;
    fields(&ctx, &c).await;
    let banda = entity(&ctx, &c).await;
    let privacy = notice(&ctx, &c, &banda, "privacy", "1").await;
    let images = notice(&ctx, &c, &banda, "images", "1").await;
    ok(save_flow(
        &ctx,
        &c,
        flow(&[
            field("birth_date", true),
            field("tax_code", false),
            field("address", true),
            json!({"type": "custom", "key": "taglia", "required": true}),
            json!({"type": "consent", "kind": "privacy", "required": true}),
        ]),
    )
    .await);

    let complete = json!({"first_name": "Giulia", "last_name": "Rinaldi", "email": "giulia@example.org",
        "birth_date": "1985-03-12", "street": "Via Roma 1", "postal_code": "37060", "city": "Sona",
        "custom": {"taglia": "M"}, "consents": [privacy]});
    let with = |changes: Value| {
        let mut body = complete.clone();
        for (k, v) in changes.as_object().unwrap() {
            body[k] = v.clone();
        }
        body
    };
    let cases = [
        (
            with(json!({"birth_date": null, "city": " ", "custom": {"taglia": ""}})),
            "family_signup.required_missing",
            vec![
                "birth_date".to_owned(),
                "city".into(),
                "custom.taglia".into(),
            ],
        ),
        (
            with(json!({"consents": []})),
            "family_signup.consent_required",
            vec![format!("consents.{privacy}")],
        ),
        (
            with(json!({"birth_date": "2015-01-01"})),
            "family_signup.adult_only",
            vec!["birth_date".into()],
        ),
        (
            with(json!({"tax_code": "RSSMIA15A41H501V"})),
            "person.tax_code_mismatch",
            vec!["tax_code".into()],
        ),
        (
            with(json!({"street": "x".repeat(201)})),
            "custom.value_invalid",
            vec!["street".into()],
        ),
        (
            with(json!({"phone": "3331234567"})),
            "family_signup.field_unexpected",
            vec!["phone".into()],
        ),
        (
            with(json!({"custom": {"taglia": "M", "allergie": "noci"}})),
            "family_signup.field_unexpected",
            vec!["custom.allergie".into()],
        ),
        (
            with(json!({"consents": [privacy, images]})),
            "family_signup.field_unexpected",
            vec![format!("consents.{images}")],
        ),
        (
            with(json!({"custom": {"taglia": 4}})),
            "custom.value_invalid",
            vec!["custom.taglia".into()],
        ),
    ];
    for (body, expected, at) in cases {
        let r = signup(&ctx, body).await;
        assert_eq!((r.status.as_u16(), code(&r)), (400, expected), "{}", r.body);
        let shown: Vec<&String> = r.body["error"]["fields"]
            .as_object()
            .unwrap()
            .keys()
            .collect();
        assert_eq!(shown, at.iter().collect::<Vec<_>>());
    }
    assert!(waiting(&ctx).await.is_empty(), "niente a metà");
    assert!(last_link(&ctx, "giulia@example.org").await.is_none());

    // in attesa: cifrati, uno per persona, e la scheda ha solo nome ed email
    assert_eq!(signup(&ctx, complete.clone()).await.status, 204);
    assert_eq!(
        signup(&ctx, with(json!({"city": "Verona"}))).await.status,
        204
    );
    let kept = waiting(&ctx).await;
    assert_eq!(kept.len(), 1);
    assert!(!kept[0].windows(6).any(|w| w == b"Verona"), "è cifrata");
    let found = ok(call(&ctx, &c, "GET", "/api/persons?q=Rinaldi", None).await);
    assert_eq!(found["items"][0]["city"], Value::Null);

    // un'altra persona con l'email di un invito in attesa non ci scrive i suoi dati
    let other = with(json!({"first_name": "Paolo", "city": "Bussolengo"}));
    assert_eq!(signup(&ctx, other).await.status, 204);
    assert_eq!(waiting(&ctx).await, kept);

    // entrata: i dati sono sulla scheda; con l'account attivo si tengono solo quelli della stessa
    // persona, che decide nel portale
    accept(&ctx, &last_link(&ctx, "giulia@example.org").await.unwrap()).await;
    assert!(waiting(&ctx).await.is_empty());
    let other = with(json!({"first_name": "Paolo", "city": "Bussolengo"}));
    for (body, kept) in [(other, 0), (complete.clone(), 1)] {
        assert_eq!(signup(&ctx, body).await.status, 204);
        assert_eq!(waiting(&ctx).await.len(), kept);
    }
    let paolo = ok(call(&ctx, &c, "GET", "/api/persons?q=Paolo", None).await);
    assert_eq!(paolo["items"], json!([]), "nessuna scheda nuova");
    let link = last_link(&ctx, "giulia@example.org").await.unwrap();
    assert!(link.contains("/accesso?token="), "{link}");
}

#[laravel::test]
async fn i_dati_si_scrivono_con_la_password(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    turn_on(&ctx, &c).await;
    fields(&ctx, &c).await;
    let banda = entity(&ctx, &c).await;
    let privacy = notice(&ctx, &c, &banda, "privacy", "1").await;
    let images = notice(&ctx, &c, &banda, "images", "1").await;
    let custom = |key: &str| json!({"type": "custom", "key": key, "required": false});
    let consent = |kind: &str| json!({"type": "consent", "kind": kind, "required": false});
    ok(save_flow(
        &ctx,
        &c,
        flow(&[
            field("birth_date", false),
            field("sex", false),
            field("tax_code", false),
            field("phone", false),
            field("address", false),
            custom("taglia"),
            custom("note_mensa"),
            custom("allergie"),
            consent("privacy"),
            consent("images"),
        ]),
    )
    .await);

    // la segreteria ha già la scheda, con il telefono e un campo scritti da lei
    let laura = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(
            json!({"first_name": "Laura", "last_name": "Bianchi", "email": "laura@example.org",
            "phone": "0451234567"}),
        ),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let custom_path = format!("/api/persons/{laura}/custom");
    let mine = Some(json!({"values": {"taglia": "S"}}));
    ok(call(&ctx, &c, "PUT", &custom_path, mine).await);
    // il codice fiscale che darà è già di un'altra scheda: il resto si salva lo stesso
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Laura", "last_name": "Doppia", "tax_code": "BNCLRA85C52L781I"})),
    )
    .await);

    let body = json!({"first_name": "laura", "last_name": "BIANCHI", "email": "laura@example.org",
        "birth_date": "1985-03-12", "sex": "F", "tax_code": "BNCLRA85C52L781I",
        "phone": "3331234567", "street": "Via Roma 1", "postal_code": "37060", "city": "Sona",
        "province": "vr", "country": "IT",
        "custom": {"taglia": "L", "note_mensa": "niente", "allergie": "noci"},
        "consents": [privacy, images]});
    let r = signup(&ctx, body).await;
    assert_eq!(r.status, 204, "{}", r.body);
    // nel frattempo l'informativa sulle immagini è sostituita: quel consenso si salta
    notice(&ctx, &c, &banda, "images", "2").await;
    let cookie = accept(&ctx, &last_link(&ctx, "laura@example.org").await.unwrap()).await;
    ok(call(&ctx, &cookie, "GET", "/api/me", None).await);
    assert!(waiting(&ctx).await.is_empty());

    let p = ok(call(&ctx, &c, "GET", &format!("/api/persons/{laura}"), None).await);
    let shown = |k: &str| p[k].as_str().map(str::to_owned);
    assert_eq!(shown("birth_date").as_deref(), Some("1985-03-12"), "{p}");
    assert_eq!(shown("sex").as_deref(), Some("F"));
    assert_eq!(shown("city").as_deref(), Some("Sona"));
    assert_eq!(shown("province").as_deref(), Some("VR"));
    assert_eq!(shown("tax_code"), None, "è di un'altra scheda");
    assert_eq!(
        shown("phone").as_deref(),
        Some("+390451234567"),
        "il telefono della segreteria resta"
    );
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        let (custom, special): (Value, Option<Vec<u8>>) =
            sql::query("select custom, custom_special_enc from person where id = $1::uuid")
                .bind(&laura)
                .one()
                .await?;
        assert_eq!(custom, json!({"taglia": "S", "note_mensa": "niente"}));
        assert!(special.is_some(), "le allergie sono cifrate");
        let acts: Vec<(String, String, bool)> = sql::query(
            "select n.kind, c.channel, c.given_by_account_id = a.id and c.granted
             from consent c join notice n on n.id = c.notice_id
             join account a on a.person_id = c.person_id where c.person_id = $1::uuid",
        )
        .bind(&laura)
        .all()
        .await?;
        assert_eq!(acts, [("privacy".into(), "online".into(), true)]);
        let traces: Vec<bool> = sql::query(
            "select coalesce(before, after) ->> 'payload_enc' = '[redatto]'
             from audit_log where entity = 'family_signup_request'",
        )
        .scalar_all()
        .await?;
        assert!(!traces.is_empty());
        assert!(traces.iter().all(|t| *t), "l'audit non tiene i dati");
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    // dati in attesa illeggibili o vecchi: chi entra entra, e i vecchi si cancellano
    for email in ["ugo@example.org", "ida@example.org"] {
        let body = json!({"first_name": "Nuovo", "last_name": "Neri", "email": email,
            "consents": [privacy]});
        assert_eq!(signup(&ctx, body).await.status, 204);
    }
    tenancy::run(tenant, async || {
        sql::query(
            "update family_signup_request r set payload_enc = 'x'::bytea from person p
             where p.id = r.person_id and p.email = 'ugo@example.org'",
        )
        .exec()
        .await?;
        sql::query(
            "update family_signup_request r set created_at = now() - interval '31 days' from person p
             where p.id = r.person_id and p.email = 'ida@example.org'",
        )
        .exec()
        .await
    })
    .await
    .unwrap();
    accept(&ctx, &last_link(&ctx, "ugo@example.org").await.unwrap()).await;
    assert_eq!(waiting(&ctx).await.len(), 1);

    // un rifiuto registrato dopo l'invio vale più del consenso in attesa
    let body = json!({"first_name": "Eva", "last_name": "Neri", "email": "eva@example.org",
        "consents": [privacy]});
    assert_eq!(signup(&ctx, body).await.status, 204);
    let acts = async |change: &'static str| -> Vec<bool> {
        tenancy::run(tenant, async || {
            if !change.is_empty() {
                sql::query(change).bind(&privacy).exec().await?;
            }
            sql::query(
                "select c.granted from consent c join person p on p.id = c.person_id
                 where p.email = 'eva@example.org'",
            )
            .scalar_all()
            .await
        })
        .await
        .unwrap()
    };
    let refusal = "insert into consent (person_id, notice_id, granted, channel)
        select id, $1::uuid, false, 'desk' from person where email = 'eva@example.org'";
    assert_eq!(acts(refusal).await, [false]);
    accept(&ctx, &last_link(&ctx, "eva@example.org").await.unwrap()).await;
    assert_eq!(acts("").await, [false]);
    app::actions::family_signups::expire().await.unwrap();
    assert!(waiting(&ctx).await.is_empty());
}

/// Il codice fiscale di chi è nato a Verona, calcolato come fa la pagina.
async fn tax_code(ctx: &Ctx, first: &str, last: &str, born: &str) -> String {
    let body = json!({"first_name": first, "last_name": last, "birth_date": born, "sex": "M",
        "birth_place": "Verona"});
    ok(public(ctx, "POST", "/api/public/tax-code", Some(body)).await)["tax_code"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Le schede con questa email: id, codice fiscale, se ha dati in attesa.
async fn cards(ctx: &Ctx, email: &str) -> Vec<(Uuid, Option<String>, bool)> {
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        sql::query(
            "select p.id, p.tax_code, r.id is not null from person p
             left join family_signup_request r on r.person_id = p.id
             where p.email = $1 order by p.created_at, p.id",
        )
        .bind(email)
        .all()
        .await
    })
    .await
    .unwrap()
}

#[laravel::test]
async fn il_codice_fiscale_ritrova_la_scheda_solo_con_la_sua_email(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    turn_on(&ctx, &c).await;

    // un minore si riconosce anche dal solo codice, e l'errore è su quel campo
    let r = signup(
        &ctx,
        json!({"first_name": "Mia", "last_name": "Rossi", "email": "mia@example.org",
            "tax_code": "RSSMIA15A41H501V"}),
    )
    .await;
    assert_eq!(code(&r), "family_signup.adult_only", "{}", r.body);
    assert!(r.body["error"]["fields"]["tax_code"].is_string());

    // nel flusso predefinito si chiede subito, obbligatorio
    let shown = ok(public(&ctx, "GET", "/api/public/family-signup", None).await);
    assert_eq!(shown["steps"][0]["items"][2], field("tax_code", true));
    let r = signup(
        &ctx,
        json!({"first_name": "Luca", "last_name": "Verdi", "email": "verdi@example.org"}),
    )
    .await;
    assert_eq!(code(&r), "family_signup.required_missing", "{}", r.body);
    assert!(r.body["error"]["fields"]["tax_code"].is_string());

    let person = async |first: &str, email: &str, tax_code: Option<&str>| -> Uuid {
        let body = json!({"first_name": first, "last_name": "Verdi", "email": email,
            "tax_code": tax_code});
        ok(call(&ctx, &c, "POST", "/api/persons", Some(body)).await)["id"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap()
    };
    let send = async |first: &str, email: &str, tax_code: &str| {
        let body = json!({"first_name": first, "last_name": "Verdi", "email": email,
            "tax_code": tax_code});
        let r = signup(&ctx, body).await;
        assert_eq!(r.status, 204, "{}", r.body);
    };
    let luca = tax_code(&ctx, "Gianluca", "Verdi", "1980-01-10").await;
    let figlio = tax_code(&ctx, "Gianluca", "Verdi", "2001-05-20").await;
    let ugo = tax_code(&ctx, "Ugo", "Verdi", "1970-02-03").await;

    // stessa email e stesso codice: è la sua scheda, anche col nome scritto in un altro modo
    let known = person("Gianluca", "verdi@example.org", Some(&luca)).await;
    send("Gian Luca", "verdi@example.org", &luca).await;
    assert_eq!(
        cards(&ctx, "verdi@example.org").await,
        [(known, Some(luca.clone()), true)]
    );

    // invito in attesa: un altro codice, anche con lo stesso nome, non lascia dati
    let before = waiting(&ctx).await;
    send("Gianluca", "verdi@example.org", &figlio).await;
    assert_eq!(waiting(&ctx).await, before);
    assert_eq!(cards(&ctx, "verdi@example.org").await.len(), 1);
    send("Luca", "verdi@example.org", &luca).await;
    assert_ne!(waiting(&ctx).await, before, "lo stesso codice sostituisce");

    // stessa email e stesso nome ma un altro codice, senza account: è un'altra persona
    let padre = person("Ugo", "ugo@example.org", Some(&ugo)).await;
    let nipote = tax_code(&ctx, "Ugo", "Verdi", "2000-02-03").await;
    send("Ugo", "ugo@example.org", &nipote).await;
    let two = cards(&ctx, "ugo@example.org").await;
    assert_eq!(two.len(), 2);
    assert_eq!(two[0], (padre, Some(ugo.clone()), false));
    assert_eq!((&two[1].1, two[1].2), (&None, true));
    accept(&ctx, &last_link(&ctx, "ugo@example.org").await.unwrap()).await;
    assert_eq!(cards(&ctx, "ugo@example.org").await[1].1, Some(nipote));

    // la scheda senza codice si riconosce dal nome e lo riceve con la password
    let ivo = tax_code(&ctx, "Ivo", "Verdi", "1975-07-07").await;
    let senza = person("Ivo", "ivo@example.org", None).await;
    send("ivo", "ivo@example.org", &ivo).await;
    assert_eq!(cards(&ctx, "ivo@example.org").await, [(senza, None, true)]);
    accept(&ctx, &last_link(&ctx, "ivo@example.org").await.unwrap()).await;
    assert_eq!(
        cards(&ctx, "ivo@example.org").await,
        [(senza, Some(ivo.clone()), false)]
    );

    // il codice di un'altra scheda con un'altra email non la tocca: nasce una scheda senza codice
    send("Ivo", "altro@example.org", &ivo).await;
    accept(&ctx, &last_link(&ctx, "altro@example.org").await.unwrap()).await;
    let altro = cards(&ctx, "altro@example.org").await;
    assert_eq!(altro.len(), 1);
    assert_ne!(altro[0].0, senza);
    assert_eq!((&altro[0].1, altro[0].2), (&None, false));
    assert_eq!(
        cards(&ctx, "ivo@example.org").await,
        [(senza, Some(ivo.clone()), false)]
    );

    // un codice importato male, da verificare, non fa della stessa persona un'altra: resta alla segreteria
    let teo = tax_code(&ctx, "Teo", "Verdi", "1990-04-04").await;
    let importata = person("Teo", "teo@example.org", None).await;
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        sql::query(
            "update person set tax_code = 'SBAGLIATO', tax_code_status = 'to_verify' where id = $1",
        )
        .bind(importata)
        .exec()
        .await
    })
    .await
    .unwrap();
    send("Teo", "teo@example.org", &teo).await;
    let wrong = Some("SBAGLIATO".to_owned());
    assert_eq!(
        cards(&ctx, "teo@example.org").await,
        [(importata, wrong.clone(), true)]
    );
    accept(&ctx, &last_link(&ctx, "teo@example.org").await.unwrap()).await;
    // i dati mandati per chi era già in anagrafica li conferma lui dal portale, non l'invito
    assert_eq!(
        cards(&ctx, "teo@example.org").await,
        [(importata, wrong, true)]
    );
    let path = format!("/api/persons/{importata}");
    let card = ok(call(&ctx, &c, "GET", &path, None).await);
    assert_eq!(card["birth_date"], Value::Null);

    // padre e figlio con lo stesso nome e la stessa email: la data di nascita li distingue
    let body = json!({"first_name": "Mario", "last_name": "Verdi", "email": "mario@example.org",
        "birth_date": "2014-05-05"});
    ok(call(&ctx, &c, "POST", "/api/persons", Some(body)).await);
    let padre = tax_code(&ctx, "Mario", "Verdi", "1980-05-05").await;
    send("Mario", "mario@example.org", &padre).await;
    let two = cards(&ctx, "mario@example.org").await;
    assert_eq!(two.len(), 2);
    assert_eq!((two[0].2, two[1].2), (false, true), "i dati al padre");

    // la scheda ha già un account con un'altra email: arriva il link di accesso, e i dati li propone
    // il portale
    let body = json!({"first_name": "Ivo", "last_name": "Verdi", "email": "nuova@example.org",
        "tax_code": ivo});
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/persons/{senza}"),
        Some(body),
    )
    .await);
    send("Ivo", "nuova@example.org", &ivo).await;
    assert_eq!(
        cards(&ctx, "nuova@example.org").await,
        [(senza, Some(ivo.clone()), true)]
    );
    let link = last_link(&ctx, "ivo@example.org").await.unwrap();
    assert!(link.contains("/accesso?token="), "{link}");
}

#[laravel::test]
async fn due_registrazioni_insieme_usano_la_stessa_scheda(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    turn_on(&ctx, &c).await;
    ok(save_flow(&ctx, &c, json!({"steps": [who()]})).await);
    // su compiti distinti: le transazioni si contendono davvero l'email
    let mut set = tokio::task::JoinSet::new();
    for email in ["insieme@example.org", "Insieme@Example.org"].repeat(4) {
        let (app, slug) = (ctx.app.clone(), ctx.a.clone());
        set.spawn(async move {
            let body = json!({"first_name": "Ada", "last_name": "Neri", "email": email});
            let path = "/api/public/family-signup";
            send(&app, "POST", &slug, path, None, Some(body)).await
        });
    }
    let outcomes = set.join_all().await;
    assert!(outcomes.iter().all(|r| r.status == 204));
    assert_eq!(waiting(&ctx).await.len(), 1);
    let found = ok(call(&ctx, &c, "GET", "/api/persons?q=Ada", None).await);
    assert_eq!(found["items"].as_array().unwrap().len(), 1);
}

#[laravel::test]
async fn chi_ha_gia_un_account_decide_nel_portale(app: laravel::Application) {
    const PATH: &str = "/api/portal/family-signup";
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    turn_on(&ctx, &c).await;
    fields(&ctx, &c).await;
    let banda = entity(&ctx, &c).await;
    let privacy = notice(&ctx, &c, &banda, "privacy", "1").await;
    let images = notice(&ctx, &c, &banda, "images", "1").await;
    let custom = |key: &str| json!({"type": "custom", "key": key, "required": false});
    let consent = |kind: &str| json!({"type": "consent", "kind": kind, "required": false});
    ok(save_flow(
        &ctx,
        &c,
        flow(&[
            field("tax_code", false),
            field("phone", false),
            field("address", false),
            custom("taglia"),
            custom("allergie"),
            consent("privacy"),
            consent("images"),
        ]),
    )
    .await);
    let laura = |more: Value| {
        let mut body = json!({"first_name": "Laura", "last_name": "Bianchi",
            "email": "laura@example.org", "consents": [privacy]});
        body.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        body
    };
    let send = async |more: Value| {
        let r = signup(&ctx, laura(more)).await;
        assert_eq!(r.status, 204, "{}", r.body);
    };

    // la prima volta, senza altri dati che il telefono e un consenso
    send(json!({"phone": "0451234567"})).await;
    let me = accept(&ctx, &last_link(&ctx, "laura@example.org").await.unwrap()).await;
    let shown = async || ok(call(&ctx, &me, "GET", PATH, None).await);
    let confirm = async |sent_at: &Value| {
        call(&ctx, &me, "POST", PATH, Some(json!({"sent_at": sent_at}))).await
    };
    assert_eq!(shown().await, Value::Null);
    assert_eq!(public(&ctx, "GET", PATH, None).await.status, 401);

    // di nuovo, con l'account attivo: arriva il link di accesso e la scheda non cambia da sola
    let full = json!({"tax_code": "BNCLRA85C52L781I", "phone": "3331234567", "street": "Via Roma 1",
        "city": "Sona", "custom": {"taglia": "L", "allergie": "noci"}, "consents": [privacy, images]});
    send(full.clone()).await;
    let link = last_link(&ctx, "laura@example.org").await.unwrap();
    assert!(link.contains("/accesso?token="), "{link}");
    let p = shown().await;
    let added = &p["person"];
    assert_eq!(added["tax_code"], "BNCLRA85C52L781I", "{p}");
    assert_eq!(added["birth_date"], "1985-03-12", "dal codice fiscale");
    assert_eq!(
        (&added["city"], &added["country"]),
        (&json!("Sona"), &json!("IT"))
    );
    assert_eq!(added["phone"], Value::Null, "sulla scheda c'è già");
    assert_eq!(p["values"], json!({"taglia": "L", "allergie": "noci"}));
    assert_eq!(p["fields"].as_array().unwrap().len(), 2);
    let consents = p["consents"].as_array().unwrap();
    assert_eq!(consents.len(), 1, "la privacy è già accettata");
    assert_eq!(consents[0]["id"], json!(images));

    // un'altra persona con la stessa email non sostituisce i dati; un altro account non li vede
    let other = json!({"first_name": "Piero", "tax_code": null});
    send(other).await;
    assert_eq!(shown().await["sent_at"], p["sent_at"]);
    assert_eq!(ok(call(&ctx, &c, "GET", PATH, None).await), Value::Null);

    // si conferma solo ciò che si è visto
    send(full.clone()).await;
    let r = confirm(&p["sent_at"]).await;
    assert_eq!(
        (r.status.as_u16(), code(&r)),
        (400, "family_signup.replaced")
    );
    let again = shown().await;
    assert_eq!(
        again["person"], p["person"],
        "niente è stato scritto né tolto"
    );
    assert_eq!(confirm(&again["sent_at"]).await.status, 204);
    assert_eq!(confirm(&again["sent_at"]).await.status, 404);
    assert_eq!(shown().await, Value::Null);
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    let card =
        async || {
            tenancy::run(tenant, async || {
                sql::query(
                "select p.tax_code, p.phone, p.city, p.custom, p.custom_special_enc is not null,
                        (select count(*) from consent c where c.person_id = p.id)
                 from person p where p.email = 'laura@example.org'",
            )
            .one::<(Option<String>, Option<String>, Option<String>, Value, bool, i64)>()
            .await
            })
            .await
            .unwrap()
        };
    let written = card().await;
    assert_eq!(
        written,
        (
            Some("BNCLRA85C52L781I".into()),
            Some("+390451234567".into()),
            Some("Sona".into()),
            json!({"taglia": "L"}),
            true,
            2
        )
    );

    // niente di nuovo: non si propone; scartati, i dati spariscono e la scheda resta
    send(full).await;
    assert_eq!(shown().await, Value::Null);
    send(json!({"custom": {"taglia": "S"}})).await;
    assert_eq!(shown().await, Value::Null, "la taglia c'è già");
    ok(call(&ctx, &me, "DELETE", PATH, None).await);
    assert!(waiting(&ctx).await.is_empty());
    assert_eq!(card().await, written);

    // il codice fiscale di un'altra scheda non si promette
    let ida = json!({"first_name": "Laura", "last_name": "Bianchi", "email": "due@example.org",
        "consents": [privacy]});
    assert_eq!(signup(&ctx, ida.clone()).await.status, 204);
    let two = accept(&ctx, &last_link(&ctx, "due@example.org").await.unwrap()).await;
    let mut ida = ida;
    ida["tax_code"] = json!("BNCLRA85C52L781I");
    assert_eq!(signup(&ctx, ida).await.status, 204);
    let p = ok(call(&ctx, &two, "GET", PATH, None).await);
    assert_eq!(p["person"]["tax_code"], Value::Null, "{p}");
    assert_eq!(p["person"]["sex"], "F");
}

#[laravel::test]
async fn il_portale_dice_chi_ha_dati_da_completare(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    turn_on(&ctx, &c).await;
    fields(&ctx, &c).await;
    let banda = entity(&ctx, &c).await;
    ok(save_flow(
        &ctx,
        &c,
        flow(&[
            field("tax_code", true),
            field("phone", true),
            field("address", true),
            field("citizenship", false),
        ]),
    )
    .await);
    let code = tax_code(&ctx, "Ugo", "Verdi", "1980-01-10").await;
    let me = json!({"first_name": "Ugo", "last_name": "Verdi", "email": "ugo@example.org",
        "tax_code": code, "phone": "3331234567", "street": "Via Roma 1", "postal_code": "37060",
        "city": "Sona"});
    assert_eq!(signup(&ctx, me).await.status, 204);
    let ugo = accept(&ctx, &last_link(&ctx, "ugo@example.org").await.unwrap()).await;
    let gaps = async || ok(call(&ctx, &ugo, "GET", "/api/portal/profile-gaps", None).await);
    assert_eq!(gaps().await, json!([]), "ha tutto");

    // un campo obbligatorio che la famiglia compila, uno interno che non la riguarda, un consenso
    let catalog = ok(call(&ctx, &c, "GET", "/api/custom-fields", None).await);
    for (key, portal, class) in [
        ("interno", "hidden", "common"),
        ("patente", "edit", "common"),
        ("diete", "edit", "special"),
    ] {
        let body = json!({"group_id": catalog[0]["id"], "key": key, "label": key, "type": "text",
            "required": true, "portal": portal, "privacy_class": class, "read_roles": ["admin"]});
        ok(call(&ctx, &c, "POST", "/api/custom-fields", Some(body)).await);
    }
    let privacy = notice(&ctx, &c, &banda, "privacy", "1").await;
    notice(&ctx, &c, &banda, "images", "1").await;
    let mia = json!({"first_name": "Mia", "last_name": "Verdi", "birth_date": "2018-04-01"});
    ok(call(&ctx, &ugo, "POST", "/api/portal/children", Some(mia)).await);
    let g = gaps().await;
    assert_eq!(g.as_array().unwrap().len(), 2, "{g}");
    let me = g[0]["person_id"].as_str().unwrap();
    assert_eq!(g[0]["first_name"], "Ugo");
    assert_eq!(g[0]["fields"], json!([]));
    assert_eq!(g[0]["custom"], json!(["patente", "diete"]));
    assert_eq!(
        g[0]["consents"],
        json!(["Testo privacy"]),
        "le immagini sono facoltative"
    );
    assert_eq!(g[1]["first_name"], "Mia");
    assert_eq!(
        g[1]["fields"],
        json!(["tax_code", "address"]),
        "niente telefono"
    );

    // compilati e accettati, chi accede sparisce dall'elenco
    let values = json!({"values": {"patente": "B", "diete": "nessuna"}});
    let path = format!("/api/portal/people/{me}/custom");
    ok(call(&ctx, &ugo, "PUT", &path, Some(values)).await);
    let path = format!("/api/portal/people/{me}/consents");
    let yes = json!({"notice_id": privacy, "granted": true});
    ok(call(&ctx, &ugo, "POST", &path, Some(yes)).await);
    let g = gaps().await;
    assert_eq!(g.as_array().unwrap().len(), 1, "{g}");

    // chi non può cambiare i dati del figlio non ne vede le mancanze
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        sql::query("update guardianship set can_enroll = false")
            .exec()
            .await
    })
    .await
    .unwrap();
    assert_eq!(gaps().await, json!([]));
}

#[laravel::test]
async fn un_campo_con_valore_fisso_non_si_mostra_e_si_salva(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = admin(&ctx).await;
    turn_on(&ctx, &c).await;
    fields(&ctx, &c).await;
    let fixed = |value: Value| {
        flow(&[json!({"type": "custom", "key": "note_mensa", "required": true, "value": value})])
    };

    // il valore deve andar bene al campo
    let wrong = save_flow(&ctx, &c, fixed(json!(4))).await;
    assert_eq!(wrong.status, 400, "{}", wrong.body);
    ok(save_flow(&ctx, &c, fixed(json!("online"))).await);
    let saved = ok(call(&ctx, &c, "GET", "/api/tenant/family-signup", None).await);
    assert_eq!(
        saved["flow"]["steps"][1]["items"][0],
        json!({"type": "custom", "key": "note_mensa", "required": false, "value": "online"})
    );

    // chi si registra non lo vede e non lo può mandare
    let shown = ok(public(&ctx, "GET", "/api/public/family-signup", None).await);
    assert_eq!(shown["steps"].as_array().unwrap().len(), 1, "{shown}");
    let body = |custom: Value| {
        json!({"first_name": "Lia", "last_name": "Neri", "email": "lia@example.org",
            "custom": custom, "consents": []})
    };
    let sent = signup(&ctx, body(json!({"note_mensa": "mio"}))).await;
    assert_eq!(
        code(&sent),
        "family_signup.field_unexpected",
        "{}",
        sent.body
    );
    assert_eq!(signup(&ctx, body(json!({}))).await.status, 204);
    accept(&ctx, &last_link(&ctx, "lia@example.org").await.unwrap()).await;

    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    let custom: Value = tenancy::run(tenant, async || {
        sql::query("select custom from person where email = 'lia@example.org'")
            .scalar_one()
            .await
    })
    .await
    .unwrap();
    assert_eq!(custom, json!({"note_mensa": "online"}));
}

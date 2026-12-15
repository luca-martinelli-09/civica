//! «I miei dati» nel portale: la mamma vede e cambia contatti e indirizzo suoi e del figlio che può
//! iscrivere, anagrafica compresa, non quelli del figlio che può solo vedere; dà e revoca i consensi facoltativi per sé e
//! come tutore, non quelli obbligatori; chi sta fuori dalla famiglia non esiste.

use crate::common::{login, setup};
use crate::offerte::{call, ok, person};
use crate::portale::account_for;
use app::sql::Fetch as _;
use app::{sql, tenancy};
use serde_json::{Value, json};

#[laravel::test]
async fn i_miei_dati_nel_portale(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let mom = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Marta", "last_name": "Bassi",
        "birth_date": "1984-05-05", "email": "marta.bassi@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kid = person(&ctx, &c, "Teo", "2016-01-01").await;
    let nephew = person(&ctx, &c, "Lia", "2017-01-01").await;
    let stranger = person(&ctx, &c, "Ugo", "2016-01-01").await;
    ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mom, "ward_id": kid, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mom, "ward_id": nephew, "kind": "other",
        "can_view": true, "can_enroll": false, "can_pay": false, "receives_communications": false, "can_sign": false}))).await);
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
    let mut notices = vec![];
    for kind in ["images", "privacy"] {
        let id = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/notices",
            Some(json!({"legal_entity_id": entity, "kind": kind,
            "version": "1", "locale": "it", "title": kind, "body": "Testo.", "self_consent_age": 14,
            "guardian_signature_rule": "one"})),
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
    let (images, privacy) = (&notices[0], &notices[1]);

    let marta = account_for(&ctx, &c, &mom, "marta.bassi@example.org").await;
    // le letture di tutta la famiglia: lei e i due minori, mai l'estraneo
    for path in ["/api/portal/people", "/api/portal/documents"] {
        let body = ok(call(&ctx, &marta, "GET", path, None).await).to_string();
        assert!([&mom, &kid, &nephew].iter().all(|p| body.contains(*p)));
        assert!(!body.contains(&stranger), "{path}");
    }
    let go = |method: &'static str, path: String, body: Option<Value>| {
        let (ctx, marta) = (&ctx, marta.clone());
        async move { call(ctx, &marta, method, &path, body).await }
    };
    let profile = |who: &str| go("GET", format!("/api/portal/people/{who}/profile"), None);

    // la propria scheda: anagrafica, consensi con l'obbligatorietà
    let me = ok(profile(&mom).await);
    assert_eq!(me["person"]["relation"], "self");
    assert_eq!(
        (me["editable"].as_bool(), me["can_sign"].as_bool()),
        (Some(true), Some(true))
    );
    assert_eq!(me["birth_date"], "1984-05-05");
    let required: Vec<(&str, bool)> = me["consents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["kind"].as_str().unwrap(),
                c["required"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(required, [("images", false), ("privacy", true)]);

    // fuori dalla famiglia non esiste, né da leggere né da scrivere
    assert_eq!(profile(&stranger).await.status, 404);
    let address = json!({"email": "marta.bassi@example.org", "phone": "333 123 4567",
        "street": "Via Roma 1", "postal_code": "37060", "city": "Sona", "province": "vr", "country": ""});
    for who in [&stranger] {
        let path = format!("/api/portal/people/{who}/profile");
        assert_eq!(go("PUT", path, Some(address.clone())).await.status, 404);
    }

    // il figlio che si può solo vedere: niente modifiche né firme
    let lia = ok(profile(&nephew).await);
    assert_eq!(
        (lia["editable"].as_bool(), lia["can_sign"].as_bool()),
        (Some(false), Some(false))
    );
    let refused = go(
        "PUT",
        format!("/api/portal/people/{nephew}/profile"),
        Some(address.clone()),
    )
    .await;
    assert_eq!(
        (
            refused.status.as_u16(),
            refused.body["error"]["code"].as_str()
        ),
        (403, Some("portal.not_editable"))
    );
    let refused = go(
        "POST",
        format!("/api/portal/people/{nephew}/contact-points"),
        Some(json!({"kind": "phone", "value": "3331234567"})),
    )
    .await;
    assert_eq!(refused.status, 403);
    let unsigned = go(
        "POST",
        format!("/api/portal/people/{nephew}/consents"),
        Some(json!({"notice_id": images, "granted": true})),
    )
    .await;
    assert_eq!(
        unsigned.body["error"]["code"],
        "enrollment.signature_not_allowed"
    );

    // contatti e indirizzo
    let bad = go(
        "PUT",
        format!("/api/portal/people/{mom}/profile"),
        Some(json!({"email": "non-una-email", "country": "IT"})),
    )
    .await;
    assert_eq!(bad.status, 400);
    assert_eq!(bad.body["error"]["fields"]["email"], "person.email_invalid");
    assert_eq!(
        go(
            "PUT",
            format!("/api/portal/people/{mom}/profile"),
            Some(address.clone())
        )
        .await
        .status,
        204
    );
    let me = ok(profile(&mom).await);
    assert_eq!(
        (
            me["phone"].as_str(),
            me["province"].as_str(),
            me["country"].as_str(),
            me["city"].as_str()
        ),
        (Some("+393331234567"), Some("VR"), Some("IT"), Some("Sona"))
    );
    // per il figlio che si può iscrivere sì
    let teo = json!({"street": "Via Roma 1", "city": "Sona"});
    assert_eq!(
        go(
            "PUT",
            format!("/api/portal/people/{kid}/profile"),
            Some(teo)
        )
        .await
        .status,
        204
    );

    // l'anagrafica del figlio, controllata come nel gestionale; fuori famiglia o senza poterlo
    // iscrivere non si cambia
    let kid_path = format!("/api/portal/people/{kid}/profile");
    let rename = json!({"first_name": "Mia"});
    let path = format!("/api/portal/people/{stranger}/profile");
    assert_eq!(go("PUT", path, Some(rename.clone())).await.status, 404);
    let path = format!("/api/portal/people/{nephew}/profile");
    assert_eq!(go("PUT", path, Some(rename)).await.status, 403);
    let bad = go(
        "PUT",
        kid_path.clone(),
        Some(json!({"tax_code": "RSSMIA15A41H501X"})),
    )
    .await;
    assert_eq!(
        (
            bad.status.as_u16(),
            bad.body["error"]["fields"]["tax_code"].as_str()
        ),
        (400, Some("person.tax_code_invalid"))
    );
    let mismatch = json!({"tax_code": "RSSMIA15A41H501V", "birth_date": "2016-01-01"});
    let bad = go("PUT", kid_path.clone(), Some(mismatch)).await;
    assert_eq!(
        bad.body["error"]["fields"]["tax_code"],
        "person.tax_code_mismatch"
    );
    let bad = go("PUT", kid_path.clone(), Some(json!({"last_name": ""}))).await;
    assert_eq!(
        (
            bad.status.as_u16(),
            bad.body["error"]["fields"]["last_name"].as_str()
        ),
        (400, Some("person.name_required"))
    );
    let anagrafica = json!({"first_name": " Mia ", "last_name": "Rossi", "tax_code": "rssmia15a41h501v",
        "birth_place": "Roma", "citizenship": "it", "street": "Via Roma 1"});
    assert_eq!(
        go("PUT", kid_path.clone(), Some(anagrafica)).await.status,
        204
    );
    let mia = ok(profile(&kid).await);
    assert_eq!(
        (
            mia["person"]["first_name"].as_str(),
            mia["person"]["last_name"].as_str(),
            mia["tax_code"].as_str(),
            mia["birth_date"].as_str(),
            mia["citizenship"].as_str()
        ),
        (
            Some("Mia"),
            Some("Rossi"),
            Some("RSSMIA15A41H501V"),
            Some("2015-01-01"),
            Some("IT")
        )
    );
    // il sesso si legge dal codice fiscale; uno che lo contraddice è rifiutato, uno coerente resta
    assert_eq!(mia["sex"], "F");
    let bad = go("PUT", kid_path.clone(), Some(json!({"sex": "M"}))).await;
    assert_eq!(
        (
            bad.status.as_u16(),
            bad.body["error"]["fields"]["tax_code"].as_str()
        ),
        (400, Some("person.tax_code_mismatch")),
        "{}",
        bad.body
    );
    assert_eq!(
        go("PUT", kid_path.clone(), Some(json!({"sex": "F"})))
            .await
            .status,
        204
    );
    assert_eq!(ok(profile(&kid).await)["sex"], "F");
    // i campi assenti restano, null svuota
    let only = json!({"birth_place": null, "street": "Via Roma 2"});
    assert_eq!(go("PUT", kid_path.clone(), Some(only)).await.status, 204);
    let mia = ok(profile(&kid).await);
    assert_eq!(
        (
            mia["person"]["first_name"].as_str(),
            mia["tax_code"].as_str(),
            mia["birth_date"].as_str(),
            mia["citizenship"].as_str(),
            mia["birth_place"].as_str(),
            mia["street"].as_str()
        ),
        (
            Some("Mia"),
            Some("RSSMIA15A41H501V"),
            Some("2015-01-01"),
            Some("IT"),
            None,
            Some("Via Roma 2")
        )
    );

    // un altro recapito, reso principale: quello di prima resta fra gli altri
    let wrong = go(
        "POST",
        format!("/api/portal/people/{mom}/contact-points"),
        Some(json!({"kind": "phone", "value": "12"})),
    )
    .await;
    assert_eq!(wrong.body["error"]["code"], "contact.phone_invalid");
    let other = ok(go(
        "POST",
        format!("/api/portal/people/{mom}/contact-points"),
        Some(json!({"kind": "email", "value": " Lavoro@Example.org ", "label": "lavoro"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // il recapito della mamma non si raggiunge passando dal figlio
    let path = format!("/api/portal/people/{kid}/contact-points/{other}");
    assert_eq!(go("DELETE", path, None).await.status, 404);
    let path = format!("/api/portal/people/{mom}/contact-points/{other}/primary");
    assert_eq!(go("POST", path, None).await.status, 204);
    let me = ok(profile(&mom).await);
    assert_eq!(me["email"], "lavoro@example.org");
    assert_eq!(me["contact_points"][0]["value"], "marta.bassi@example.org");
    let path = format!("/api/portal/people/{mom}/contact-points/{other}");
    let edit = json!({"kind": "phone", "value": "045 123456", "label": null});
    assert_eq!(go("PUT", path.clone(), Some(edit)).await.status, 204);
    assert_eq!(
        ok(profile(&mom).await)["contact_points"][0]["value"],
        "+39045123456"
    );
    assert_eq!(go("DELETE", path, None).await.status, 204);
    assert!(
        ok(profile(&mom).await)["contact_points"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // consensi: per sé, poi la revoca; l'obbligatorio non si revoca
    let consent = |who: &str, notice: &str, granted: bool| {
        go(
            "POST",
            format!("/api/portal/people/{who}/consents"),
            Some(json!({"notice_id": notice, "granted": granted})),
        )
    };
    assert_eq!(consent(&mom, images, true).await.status, 204);
    assert_eq!(ok(profile(&mom).await)["consents"][0]["status"], "granted");
    assert_eq!(consent(&mom, images, false).await.status, 204);
    let me = ok(profile(&mom).await);
    assert_eq!(me["consents"][0]["status"], "revoked");
    assert_eq!(me["consents"][0]["history"].as_array().unwrap().len(), 2);
    assert_eq!(consent(&mom, privacy, true).await.status, 204);
    let no = consent(&mom, privacy, false).await;
    assert_eq!(no.body["error"]["code"], "consent.not_revocable");
    // per il figlio come tutore
    assert_eq!(consent(&kid, images, true).await.status, 204);
    let t = ok(profile(&kid).await);
    assert_eq!(t["consents"][0]["status"], "granted");
    assert_eq!(
        t["consents"][0]["history"][0]["given_by_name"],
        "Marta Bassi"
    );
    assert_eq!(t["consents"][0]["history"][0]["channel"], "online");
    assert_eq!(consent(&kid, images, false).await.status, 204);
    assert_eq!(ok(profile(&kid).await)["consents"][0]["status"], "revoked");

    // lo storico delle modifiche ha l'account di chi accede
    let tenant = ctx.tenant(&ctx.a).await;
    let mom_id: uuid::Uuid = mom.parse().unwrap();
    let authors: Vec<(Option<uuid::Uuid>,)> = tenancy::run(tenant, async || {
        sql::query(
            "select account_id from audit_log where entity = 'person' and entity_id = $1 and action = 'update'
             and after ->> 'phone' is not null",
        )
        .bind(mom_id)
        .all()
        .await
    })
    .await
    .unwrap();
    assert!(
        !authors.is_empty() && authors.iter().all(|(a,)| a.is_some()),
        "{authors:?}"
    );
    let kid_id: uuid::Uuid = kid.parse().unwrap();
    let renamed: Vec<(Option<uuid::Uuid>,)> = tenancy::run(tenant, async || {
        sql::query(
            "select account_id from audit_log where entity = 'person' and entity_id = $1 and action = 'update'
             and after ->> 'first_name' = 'Mia'",
        )
        .bind(kid_id)
        .all()
        .await
    })
    .await
    .unwrap();
    assert!(
        !renamed.is_empty() && renamed.iter().all(|(a,)| a.is_some()),
        "{renamed:?}"
    );
}

/// I campi personalizzati nell'area riservata: `hidden` non si vede mai, `read` si legge ma non si
/// scrive, `edit` si scrive per sé e per il figlio che si può iscrivere; i dati particolari si
/// decifrano, si cifrano e la lettura resta nell'audit; fuori dalla famiglia non esiste.
#[laravel::test]
async fn campi_personalizzati_nel_portale(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let mom = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Marta", "last_name": "Bassi",
        "birth_date": "1984-05-05", "email": "marta.bassi@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kid = person(&ctx, &c, "Teo", "2016-01-01").await;
    let nephew = person(&ctx, &c, "Lia", "2017-01-01").await;
    let stranger = person(&ctx, &c, "Ugo", "2016-01-01").await;
    ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mom, "ward_id": kid, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mom, "ward_id": nephew, "kind": "other",
        "can_view": true, "can_enroll": false, "can_pay": false, "receives_communications": false, "can_sign": false}))).await);
    let list = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/option-lists",
        Some(json!({"code": "strumenti", "name": "Strumenti",
        "items": [{"code": "sax", "label": "Sassofono"}, {"code": "flauto", "label": "Flauto"}]})),
    )
    .await)["id"]
        .clone();
    let mut groups = vec![];
    for (code, name) in [("musica", "Dati musicali"), ("salute", "Salute")] {
        let g = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/custom-field-groups",
            Some(json!({"code": code, "name": name})),
        )
        .await)["id"]
            .clone();
        groups.push(g);
    }
    for field in [
        json!({"group_id": groups[0], "key": "strumento", "label": "Strumento", "type": "choice",
            "option_list_id": list, "privacy_class": "common", "portal": "edit"}),
        json!({"group_id": groups[0], "key": "anni", "label": "Anni di studio", "type": "number",
            "privacy_class": "common", "portal": "read"}),
        json!({"group_id": groups[0], "key": "note_interne", "label": "Note interne", "type": "text",
            "privacy_class": "common"}),
        json!({"group_id": groups[1], "key": "allergie", "label": "Allergie", "type": "text",
            "privacy_class": "special", "read_roles": ["admin"], "portal": "edit"}),
    ] {
        ok(call(&ctx, &c, "POST", "/api/custom-fields", Some(field)).await);
    }
    let staff = json!({"values": {"anni": 3, "note_interne": "riservato", "allergie": "polline"}});
    let path = format!("/api/persons/{kid}/custom");
    assert_eq!(call(&ctx, &c, "PUT", &path, Some(staff)).await.status, 204);

    let marta = account_for(&ctx, &c, &mom, "marta.bassi@example.org").await;
    let go = |method: &'static str, path: String, body: Option<Value>| {
        let (ctx, marta) = (&ctx, marta.clone());
        async move { call(ctx, &marta, method, &path, body).await }
    };
    let custom = |who: &str| go("GET", format!("/api/portal/people/{who}/custom"), None);
    let put = |who: &str, values: Value| {
        go(
            "PUT",
            format!("/api/portal/people/{who}/custom"),
            Some(json!({ "values": values })),
        )
    };

    // i campi `hidden` non ci sono, gli altri con chi li può cambiare e le voci degli elenchi
    let teo = ok(custom(&kid).await);
    let fields: Vec<(&str, &str, bool)> = teo["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| {
            g["fields"].as_array().unwrap().iter().map(|f| {
                (
                    g["name"].as_str().unwrap(),
                    f["key"].as_str().unwrap(),
                    f["editable"].as_bool().unwrap(),
                )
            })
        })
        .collect();
    assert_eq!(
        fields,
        [
            ("Dati musicali", "strumento", true),
            ("Dati musicali", "anni", false),
            ("Salute", "allergie", true)
        ]
    );
    assert_eq!(
        teo["groups"][0]["fields"][0]["options"][0]["label"],
        "Sassofono"
    );
    assert_eq!(
        teo["values"],
        json!({"anni": 3, "allergie": "polline"}),
        "i campi nascosti restano fuori"
    );

    // si cambiano solo i campi `edit`, con valori validi
    for values in [json!({"anni": 4}), json!({"note_interne": "x"})] {
        assert_eq!(put(&kid, values).await.status, 403);
    }
    let bad = put(&kid, json!({"strumento": "violino"})).await;
    assert_eq!(bad.body["error"]["code"], "custom.value_invalid");
    let saved = json!({"strumento": "sax", "allergie": "nessuna"});
    assert_eq!(put(&kid, saved).await.status, 204);
    assert_eq!(
        ok(custom(&kid).await)["values"],
        json!({"strumento": "sax", "anni": 3, "allergie": "nessuna"})
    );
    // il gestionale rilegge il dato particolare cifrato dal portale, e la nota interna è rimasta
    let back = ok(call(&ctx, &c, "GET", &path, None).await);
    assert_eq!(
        (&back["values"]["allergie"], &back["values"]["note_interne"]),
        (&json!("nessuna"), &json!("riservato"))
    );

    // il figlio che si può solo vedere: si legge, non si cambia
    let lia = ok(custom(&nephew).await);
    assert!(
        lia["groups"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["fields"].as_array().unwrap())
            .all(|f| f["editable"] == false)
    );
    let refused = put(&nephew, json!({"strumento": "sax"})).await;
    assert_eq!(refused.body["error"]["code"], "portal.not_editable");
    // fuori dalla famiglia non esiste
    assert_eq!(custom(&stranger).await.status, 404);
    assert_eq!(
        put(&stranger, json!({"strumento": "sax"})).await.status,
        404
    );

    // la lettura dei dati particolari dal portale resta nell'audit
    let tenant = ctx.tenant(&ctx.a).await;
    let kid_id: uuid::Uuid = kid.parse().unwrap();
    let reads: Vec<(Option<uuid::Uuid>,)> = tenancy::run(tenant, async || {
        sql::query(
            "select account_id from audit_log where entity = 'person' and entity_id = $1 and action = 'read'
             and (after ->> 'portal')::boolean",
        )
        .bind(kid_id)
        .all()
        .await
    })
    .await
    .unwrap();
    assert!(!reads.is_empty(), "{reads:?}");
}

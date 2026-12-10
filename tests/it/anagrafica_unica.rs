//! Anagrafica unica, fase 1: il soggetto `party` segue persone e organizzazioni, ha lo stesso id,
//! il tipo giusto, e la portata per sezione nasconde le persone ma non le organizzazioni.

use laravel::Application;
use laravel::db;
use uuid::Uuid;

use crate::common;

async fn party(id: Uuid) -> laravel::Result<Option<(String, String)>> {
    let rows = db::query!("select kind, display_name from party where id = {id}")
        .select()
        .await?;
    rows.first()
        .map(|r| Ok((r.try_get("kind")?, r.try_get("display_name")?)))
        .transpose()
}

#[laravel::test]
async fn il_soggetto_segue_persone_e_organizzazioni(app: Application) {
    let ctx = common::setup(&app).await;
    let a = ctx.tenant(&ctx.a).await;

    app::tenancy::run(a, async || -> laravel::Result<()> {
        let person: Uuid = db::query!(
            "insert into person (first_name, last_name, email) values ('Ada', 'Neri', 'ada@example.org') returning id"
        )
        .scalar()
        .await?
        .unwrap();
        assert_eq!(party(person).await?, Some(("person".into(), "Neri Ada".into())));

        db::query!("update person set first_name = 'Adele' where id = {person}")
            .statement()
            .await?;
        assert_eq!(party(person).await?.unwrap().1, "Neri Adele");

        let org: Uuid =
            db::query!("insert into organization (name) values ('Comune di Prova') returning id")
                .scalar()
                .await?
                .unwrap();
        assert_eq!(
            party(org).await?,
            Some(("organization".into(), "Comune di Prova".into()))
        );

        db::query!("delete from organization where id = {org}")
            .statement()
            .await?;
        assert_eq!(party(org).await?, None);
        Ok(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn una_persona_non_puo_essere_un_organizzazione(app: Application) {
    let ctx = common::setup(&app).await;
    let a = ctx.tenant(&ctx.a).await;

    let doppio = app::tenancy::run(a, async || -> laravel::Result<()> {
        let person: Uuid = db::query!(
            "insert into person (first_name, last_name) values ('Ada', 'Neri') returning id"
        )
        .scalar()
        .await?
        .unwrap();
        db::query!("insert into organization (id, name) values ({person}, 'Doppia')")
            .statement()
            .await?;
        Ok(())
    })
    .await;
    assert!(doppio.is_err(), "stesso id per persona e organizzazione");

    let tipo = app::tenancy::run(a, async || -> laravel::Result<()> {
        let id = Uuid::new_v4();
        db::query!("insert into party (id, kind, display_name) values ({id}, 'person', 'Finta')")
            .statement()
            .await?;
        db::query!("insert into organization (id, name) values ({id}, 'Finta')")
            .statement()
            .await?;
        Ok(())
    })
    .await;
    assert!(
        tipo.is_err(),
        "un'organizzazione su un soggetto di tipo persona"
    );
}

#[laravel::test]
async fn la_portata_nasconde_le_persone_non_le_organizzazioni(app: Application) {
    let ctx = common::setup(&app).await;
    let a = ctx.tenant(&ctx.a).await;

    let (visibili, attesi) = app::tenancy::run(a, async || -> laravel::Result<_> {
        let vista: Uuid = db::query!(
            "insert into person (first_name, last_name) values ('Ada', 'Vista') returning id"
        )
        .scalar()
        .await?
        .unwrap();
        let nascosta: Uuid = db::query!(
            "insert into person (first_name, last_name) values ('Bea', 'Nascosta') returning id"
        )
        .scalar()
        .await?
        .unwrap();
        let org: Uuid =
            db::query!("insert into organization (name) values ('Comune Visibile') returning id")
                .scalar()
                .await?
                .unwrap();

        let reach = format!("{{{vista}}}");
        db::query!("select set_config('app.reach', {reach}, true)")
            .select()
            .await?;
        let ids =
            db::query!("select id from party where id in ({vista}, {nascosta}, {org}) order by id")
                .select()
                .await?
                .iter()
                .map(|r| r.try_get::<Uuid>("id"))
                .collect::<laravel::Result<Vec<_>>>()?;

        let scrittura =
            db::query!("update party set email = 'x@example.org' where id = {nascosta}")
                .statement()
                .await?;
        assert_eq!(
            scrittura.rows_affected(),
            0,
            "un soggetto fuori portata si modifica"
        );

        let mut attesi = vec![vista, org];
        attesi.sort();
        Ok((ids, attesi))
    })
    .await
    .unwrap();
    assert_eq!(visibili, attesi);
}

/// I nomi dell'elenco unico per una query.
async fn parties(app: &Application, ctx: &common::Ctx, sid: &str, query: &str) -> Vec<String> {
    use laravel::testing::prelude::*;
    app.get(format!("/api/parties{query}"))
        .header("host", common::host(&ctx.a))
        .cookie("sid", sid)
        .await
        .assert_ok()
        .json()["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            format!(
                "{}:{}",
                p["kind"].as_str().unwrap(),
                p["display_name"].as_str().unwrap()
            )
        })
        .collect()
}

#[laravel::test]
async fn elenco_unico_con_tipo_e_ricerca(app: Application) {
    use laravel::testing::prelude::*;
    let ctx = common::setup(&app).await;
    let a = ctx.tenant(&ctx.a).await;
    app::tenancy::run(a, async || -> laravel::Result<()> {
        db::query!("insert into person (first_name, last_name) values ('Ada', 'Rossi'), ('Bea', 'Verdi')")
            .statement()
            .await?;
        db::query!("insert into person (first_name, last_name, deleted_at) values ('Cesto', 'Rossi', now())")
            .statement()
            .await?;
        db::query!("insert into organization (name, tax_code) values ('Rossi Costruzioni', '01234567890')")
            .statement()
            .await?;
        Ok(())
    })
    .await
    .unwrap();
    let sid = common::session(&app, &ctx.a, "anna@example.org", "password-di-a").await;

    let rossi = parties(&app, &ctx, &sid, "?q=rossi").await;
    assert_eq!(
        rossi,
        ["person:Rossi Ada", "organization:Rossi Costruzioni"]
    );
    assert_eq!(
        parties(&app, &ctx, &sid, "?q=rossi&kind=organization").await,
        ["organization:Rossi Costruzioni"]
    );
    assert_eq!(
        parties(&app, &ctx, &sid, "?q=01234567890").await,
        ["organization:Rossi Costruzioni"]
    );
    app.get("/api/parties?kind=animale")
        .header("host", common::host(&ctx.a))
        .cookie("sid", &sid)
        .await
        .assert_status(400);
}

#[laravel::test]
async fn le_coppie_di_colonne_danno_il_soggetto(app: Application) {
    let ctx = common::setup(&app).await;
    let a = ctx.tenant(&ctx.a).await;
    app::tenancy::run(a, async || -> laravel::Result<()> {
        let org: Uuid =
            db::query!("insert into organization (name) values ('Comune di Prova') returning id")
                .scalar()
                .await?
                .unwrap();
        let party: Option<Uuid> = db::query!(
            "insert into contact_point (organization_id, kind, value) values ({org}, 'email', 'comune@example.org') returning party_id"
        )
        .scalar()
        .await?;
        assert_eq!(party, Some(org));
        Ok(())
    })
    .await
    .unwrap();
}

/// Una persona di prova con l'indirizzo per la fattura, nell'ente dato.
async fn privato(tenant: Uuid) -> Uuid {
    app::tenancy::run(tenant, async || -> laravel::Result<Uuid> {
        Ok(db::query!(
            "insert into person (first_name, last_name, tax_code, street, postal_code, city, province)
             values ('Ada', 'Neri', 'NREDAA80A41L781X', 'Via Roma 1', '37060', 'Sona', 'VR') returning id"
        )
        .scalar()
        .await?
        .unwrap())
    })
    .await
    .unwrap()
}

#[laravel::test]
async fn preventivi_fatture_spese_e_pratiche_anche_a_persone(app: Application) {
    use crate::offerte::{call, ok, structure};
    use serde_json::json;

    let ctx = common::setup(&app).await;
    let c = common::login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    structure(&ctx, &c).await;
    let entity = ok(call(&ctx, &c, "POST", "/api/legal-entities", Some(json!({"code": "ssd",
        "name": "SSD Nuoto", "legal_form": "ssd", "tax_code": "07654321012", "vat_number": "07654321012",
        "address": "Via Roma 1, 37060 Sona (VR)", "fiscal_year_start_month": 1}))).await)["id"]
        .clone();
    let ada = privato(ctx.tenant(&ctx.a).await).await;
    let altrove = privato(ctx.tenant(&ctx.b).await).await;
    let bar = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Bar Sport srl",
        "vat_number": "01234567897", "address": "Piazza Bra 10, 37121 Verona (VR)"})),
    )
    .await)["id"]
        .clone();
    let lines = json!([{"description": "Corso privato", "unit_cents": 10000, "vat_rate": 22}]);
    let estimate = |party: serde_json::Value| json!({"legal_entity_id": entity, "party_id": party, "issued_on": "2026-11-03", "lines": lines});

    // il preventivo a una persona diventa una fattura con nome e cognome
    let e = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/estimates",
        Some(estimate(json!(ada))),
    )
    .await);
    assert_eq!(
        (
            e["party_id"].as_str(),
            e["organization_id"].as_str(),
            e["party_name"].as_str()
        ),
        (Some(ada.to_string().as_str()), None, Some("Neri Ada"))
    );
    let invoice = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/estimates/{}/invoice", e["id"].as_str().unwrap()),
        None,
    )
    .await);
    let xml = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/invoices/{}/xml", invoice["id"].as_str().unwrap()),
        None,
    )
    .await;
    let xml = String::from_utf8(xml.raw).unwrap();
    assert!(
        xml.contains("<Anagrafica><Nome>Ada</Nome><Cognome>Neri</Cognome></Anagrafica>")
            && xml.contains("<CodiceFiscale>NREDAA80A41L781X</CodiceFiscale>")
            && xml.contains("<CodiceDestinatario>0000000</CodiceDestinatario>"),
        "{xml}"
    );
    let mine = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/parties/{ada}/invoices"),
        None,
    )
    .await);
    assert_eq!(mine.as_array().unwrap().len(), 1);
    let mine = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/parties/{ada}/estimates"),
        None,
    )
    .await);
    assert_eq!(mine[0]["status"], "invoiced");

    // la vecchia chiave vale ancora; un soggetto diverso dalla vecchia chiave no; senza, nemmeno
    let old = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/estimates",
        Some(json!({"legal_entity_id": entity,
        "organization_id": bar, "lines": lines})),
    )
    .await);
    assert_eq!(old["party_id"], bar);
    let both = call(
        &ctx,
        &c,
        "POST",
        "/api/estimates",
        Some(json!({"legal_entity_id": entity,
        "organization_id": bar, "party_id": ada, "lines": lines})),
    )
    .await;
    assert_eq!(both.body["error"]["code"], "party.kind_mismatch");
    let none = call(
        &ctx,
        &c,
        "POST",
        "/api/estimates",
        Some(json!({"legal_entity_id": entity, "lines": lines})),
    )
    .await;
    assert_eq!(none.body["error"]["code"], "invoice.invalid");

    // la persona di un altro ente non si trova
    for path in ["/api/estimates", "/api/invoices"] {
        let r = call(&ctx, &c, "POST", path, Some(estimate(json!(altrove)))).await;
        assert_eq!(r.status, 404, "{path}");
    }
    assert_eq!(
        call(
            &ctx,
            &c,
            "GET",
            &format!("/api/parties/{altrove}/invoices"),
            None
        )
        .await
        .status,
        404
    );

    // spesa a un professionista persona, pratica con una persona come controparte
    let entity_id =
        ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"][0]["id"].clone();
    let cassa = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cash-accounts",
        Some(json!({"legal_entity_id": entity_id,
        "kind": "cash", "name": "Cassa", "methods": ["cash"]})),
    )
    .await)["id"]
        .clone();
    let spesa = ok(call(&ctx, &c, "POST", "/api/expenses", Some(json!({"cash_account_id": cassa,
        "party_id": ada, "description": "Visita medica", "amount_cents": 5000, "paid_on": "2026-11-03"}))).await)["id"]
        .as_str().unwrap().parse::<Uuid>().unwrap();
    let types = ok(call(&ctx, &c, "GET", "/api/practice-types", None).await);
    let sponsor = types
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["code"] == "sponsorship")
        .unwrap()["id"]
        .clone();
    let pratica = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/practices",
        Some(json!({"practice_type_id": sponsor,
        "legal_entity_id": entity_id, "party_id": ada, "title": "Sponsor privato"})),
    )
    .await)["id"]
        .clone();
    let p = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/practices/{}", pratica.as_str().unwrap()),
        None,
    )
    .await);
    assert_eq!(
        (
            p["party_kind"].as_str(),
            p["party_name"].as_str(),
            p["organization_id"].as_str()
        ),
        (Some("person"), Some("Neri Ada"), None)
    );
    let a = ctx.tenant(&ctx.a).await;
    let chi = app::tenancy::run(a, async || -> laravel::Result<Option<Uuid>> {
        db::query!("select party_id from expense where id = {spesa}")
            .scalar()
            .await
    })
    .await
    .unwrap();
    assert_eq!(chi, Some(ada));
}

#[laravel::test]
async fn campi_personalizzati_delle_organizzazioni(app: Application) {
    use crate::offerte::{call, ok};
    use serde_json::json;

    let ctx = common::setup(&app).await;
    let c = common::login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let group = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-field-groups",
        Some(json!({"code": "fornitore", "name": "Fornitore", "entity": "organization"})),
    )
    .await)["id"]
        .clone();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-fields",
        Some(json!({"group_id": group, "key": "iban_fornitore",
        "label": "IBAN", "type": "text", "privacy_class": "common", "read_roles": []})),
    )
    .await);
    let org = ok(call(&ctx, &c, "POST", "/api/organizations",
        Some(json!({"name": "Ditta Rossi", "custom": {"iban_fornitore": "IT60X0542811101000000123456"}}))).await)["id"]
        .as_str().unwrap().to_owned();
    let shown = ok(call(&ctx, &c, "GET", &format!("/api/organizations/{org}"), None).await);
    assert_eq!(
        shown["custom"]["iban_fornitore"],
        "IT60X0542811101000000123456"
    );

    // un campo che non c'è non passa; null toglie il valore
    let bad = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/organizations/{org}"),
        Some(json!({"name": "Ditta Rossi", "custom": {"inventato": 1}})),
    )
    .await;
    assert!(bad.status.is_client_error(), "{}", bad.body);
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/organizations/{org}"),
        Some(json!({"name": "Ditta Rossi", "custom": {"iban_fornitore": null}})),
    )
    .await);
    let shown = ok(call(&ctx, &c, "GET", &format!("/api/organizations/{org}"), None).await);
    assert_eq!(shown["custom"], json!({}));
}

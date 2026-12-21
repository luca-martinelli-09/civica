//! Modelli di documento: predefiniti alla versione 1, anteprima con lo stesso motore
//! dell'emissione, modelli pericolosi fermati, e un documento emesso che non cambia quando il
//! modello passa a una nuova versione.

use crate::common::{Ctx, login, send, setup};
use app::sql::{self, Fetch as _};
use app::tenancy;
use axum::http::StatusCode;
use serde_json::{Value, json};
use uuid::Uuid;

async fn call(
    ctx: &Ctx,
    cookie: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, method, &ctx.a, path, Some(cookie), body).await
}

#[laravel::test]
async fn versioni_anteprima_ed_emissione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();

    let list = call(&ctx, &c, "GET", "/api/document-templates", None).await;
    assert_eq!(list.status, StatusCode::OK);
    let codes: Vec<&str> = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["code"].as_str().unwrap())
        .collect();
    assert_eq!(
        codes,
        [
            "attestato-frequenza",
            "biglietto",
            "carta-intestata",
            "email",
            "lettera",
            "lettera-incarico",
            "ricevuta",
            "riepilogo-730",
            "riepilogo-iscrizione",
            "tessera",
            "verbale-consegna"
        ]
    );
    assert!(
        list.body
            .as_array()
            .unwrap()
            .iter()
            .all(|t| t["version"] == 1)
    );

    // anteprima della ricevuta con i dati d'esempio, testo dell'utente sempre con escape
    let receipt = call(&ctx, &c, "GET", "/api/document-templates/ricevuta", None).await;
    let html = receipt.body["template"]["html"]
        .as_str()
        .unwrap()
        .to_owned()
        + "<p>{{ '<script>' }}</p>";
    let preview = call(
        &ctx,
        &c,
        "POST",
        "/api/document-templates/preview",
        Some(json!({"kind": "receipt", "paper": "a4", "html": html, "format": "html"})),
    )
    .await;
    assert_eq!(preview.status, StatusCode::OK);
    let page = String::from_utf8(preview.raw).unwrap();
    assert!(
        page.contains("Giulia Rossi") && page.contains("205,00 €"),
        "{page}"
    );
    assert!(page.contains("&lt;script&gt;") && !page.contains("<script>"));

    // niente file, niente cicli senza fine
    for bad in [
        "{% include 'segreti.html' %}",
        "{% for i in range(100000) %}{% for j in range(100000) %}x{% endfor %}{% endfor %}",
        "{{ person.first_name",
    ] {
        let res = call(
            &ctx,
            &c,
            "POST",
            "/api/document-templates/preview",
            Some(json!({"kind": "letter", "paper": "a4", "html": bad, "format": "html"})),
        )
        .await;
        assert_eq!(res.status, StatusCode::BAD_REQUEST, "{bad}");
        assert_eq!(res.body["error"]["code"], "template.invalid");
        assert!(res.body["error"]["detail"].is_string());
    }
    let res = call(
        &ctx,
        &c,
        "POST",
        "/api/document-templates/lettera/versions",
        Some(json!({"name": "Lettera", "paper": "a4", "html": "{% if %}"})),
    )
    .await;
    assert_eq!(
        res.status,
        StatusCode::BAD_REQUEST,
        "un modello rotto non si salva"
    );

    // emissione: i dati si fissano, la versione resta quella del momento
    let person = call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Sole", "city": "Sona"})),
    )
    .await;
    let person = person.body["id"].as_str().unwrap().to_owned();
    let doc = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{person}/issued-documents"),
        Some(json!({"code": "lettera"})),
    )
    .await;
    assert_eq!(doc.status, StatusCode::CREATED, "{}", doc.body);
    assert_eq!(doc.body["template_version"], 1);
    let not_issuable = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{person}/issued-documents"),
        Some(json!({"code": "ricevuta"})),
    )
    .await;
    assert_eq!(not_issuable.body["error"]["code"], "template.not_issuable");

    // l'attestato porta l'iscrizione vera della persona, mai quella d'esempio; senza, non si emette
    let attestato = || {
        let (ctx, c, person) = (&ctx, c.clone(), person.clone());
        async move {
            call(
                ctx,
                &c,
                "POST",
                &format!("/api/persons/{person}/issued-documents"),
                Some(json!({"code": "attestato-frequenza"})),
            )
            .await
        }
    };
    assert_eq!(
        attestato().await.body["error"]["code"],
        "template.no_enrollment"
    );
    let (unit, kind) = crate::offers::structure(&ctx, &c).await;
    let offer = crate::offers::ok(
        call(
            &ctx,
            &c,
            "POST",
            "/api/offers",
            Some(
                json!({"code": "nuoto", "name": "Nuoto ragazzi", "offer_type_id": kind,
                        "section_id": unit, "status": "published"}),
            ),
        )
        .await,
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    crate::offers::ok(
        call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": person})),
        )
        .await,
    );
    let cert = attestato().await;
    assert_eq!(cert.status, StatusCode::CREATED, "{}", cert.body);
    let data: Value = tenancy::run(ctx.tenant(&ctx.a).await, async || {
        sql::query("select data from issued_document where id = $1")
            .bind(Uuid::parse_str(cert.body["id"].as_str().unwrap()).unwrap())
            .scalar_one::<Value>()
            .await
    })
    .await
    .unwrap();
    assert_eq!(data["enrollment"]["offer"], "Nuoto ragazzi");

    let v2 = call(&ctx, &c, "POST", "/api/document-templates/lettera/versions",
        Some(json!({"name": "Lettera", "paper": "a4", "html": "<p>Nuovo testo per {{ person.first_name }}</p>"}))).await;
    assert_eq!(v2.status, StatusCode::CREATED, "{}", v2.body);
    assert_eq!(v2.body["version"], 2);
    let detail = call(&ctx, &c, "GET", "/api/document-templates/lettera", None).await;
    assert_eq!(detail.body["template"]["version"], 2);
    assert_eq!(
        detail.body["versions"][1]["issued"], 1,
        "il documento resta sulla versione 1"
    );
    let old = call(
        &ctx,
        &c,
        "GET",
        "/api/document-templates/lettera?version=1",
        None,
    )
    .await;
    assert!(
        old.body["template"]["html"]
            .as_str()
            .unwrap()
            .contains("Gentile")
    );
    let issued = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{person}/issued-documents"),
        None,
    )
    .await;
    assert_eq!(issued.body[0]["template_version"], 1);

    // una versione salvata non si riscrive, neanche dal database
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    let err = tenancy::run(tenant, async || {
        sql::query("update document_template set html = 'x' where code = 'lettera' and version = 1")
            .exec()
            .await
    })
    .await;
    assert!(err.is_err());

    if std::env::var("PDF_SERVICE_URL").is_ok() {
        let id = doc.body["id"].as_str().unwrap();
        let pdf = call(
            &ctx,
            &c,
            "GET",
            &format!("/api/issued-documents/{id}/pdf"),
            None,
        )
        .await;
        assert_eq!(pdf.status, StatusCode::OK);
        assert!(pdf.raw.starts_with(b"%PDF"));
        let card = call(&ctx, &c, "GET", "/api/document-templates/tessera", None).await;
        let pdf = call(
            &ctx,
            &c,
            "POST",
            "/api/document-templates/preview",
            Some(json!({"kind": "membership_card",
            "paper": "cr80", "html": card.body["template"]["html"], "format": "pdf"})),
        )
        .await;
        assert!(pdf.raw.starts_with(b"%PDF"));
    }
}

/// L'editor visivo: chi ha solo `template.edit` cambia i testi della lettera d'incarico senza
/// toccare il resto e senza poter pubblicare codice; una ricevuta senza un campo obbligatorio non
/// si pubblica, nemmeno dal codice.
#[laravel::test]
async fn testi_modificabili_e_campi_obbligatori(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let person = call(
        &ctx,
        &admin,
        "POST",
        "/api/persons",
        Some(
            json!({"first_name": "Rita", "last_name": "Testi", "email": "rita.testi@example.org"}),
        ),
    )
    .await;
    let person = person.body["id"].as_str().unwrap().to_owned();
    let account = call(
        &ctx,
        &admin,
        "POST",
        "/api/accounts/invitations",
        Some(json!({"person_id": person})),
    )
    .await;
    let account = account.body["account_id"].as_str().unwrap().to_owned();
    let role = call(&ctx, &admin, "POST", "/api/roles",
        Some(json!({"key": "redazione", "name": "Redazione", "permissions": ["person.read", "template.edit"]}))).await;
    call(
        &ctx,
        &admin,
        "POST",
        "/api/role-assignments",
        Some(json!({"account_id": account, "role_id": role.body["id"]})),
    )
    .await;
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    crate::common::activate(
        tenant,
        Uuid::parse_str(&account).unwrap(),
        "password-di-rita",
    )
    .await;
    let rita = login(
        &ctx.app,
        &ctx.a,
        "rita.testi@example.org",
        "password-di-rita",
    )
    .await
    .session_cookie
    .unwrap();

    let before = call(
        &ctx,
        &rita,
        "GET",
        "/api/document-templates/lettera-incarico",
        None,
    )
    .await;
    assert_eq!(before.status, StatusCode::OK, "{}", before.body);
    let r = call(&ctx, &rita, "POST", "/api/document-templates/lettera-incarico/texts", Some(json!({"texts": [
        {"name": "condizioni", "html": "<p>Il compenso si paga <strong>entro il 10</strong> del mese successivo, {{ person.first_name }}.</p>"}
    ]}))).await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.body);
    assert_eq!(r.body["version"], 2);
    let after = call(
        &ctx,
        &rita,
        "GET",
        "/api/document-templates/lettera-incarico",
        None,
    )
    .await;
    let html = after.body["template"]["html"].as_str().unwrap();
    assert!(html.contains("<strong>entro il 10</strong>"));
    assert!(
        html.contains("{% if engagement is defined %}"),
        "il resto non cambia"
    );
    assert!(!html.contains("si paga con bonifico sul conto"));

    // niente istruzioni né testi che il modello non ha
    for (name, text) in [
        ("condizioni", "{% if true %}x{% endif %}"),
        ("condizioni", "<p style=\"x\">a</p>"),
        ("altro", "a"),
    ] {
        let r = call(
            &ctx,
            &rita,
            "POST",
            "/api/document-templates/lettera-incarico/texts",
            Some(json!({"texts": [{"name": name, "html": text}]})),
        )
        .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST, "{text}");
    }
    // il codice resta a chi ha `template.code`
    let code = call(
        &ctx,
        &rita,
        "POST",
        "/api/document-templates/lettera-incarico/versions",
        Some(json!({"name": "x", "paper": "a4", "html": "<p>x</p>"})),
    )
    .await;
    assert_eq!(code.status, StatusCode::FORBIDDEN);
    let preview = call(
        &ctx,
        &rita,
        "POST",
        "/api/document-templates/preview",
        Some(json!({"kind": "letter", "paper": "a4", "html": html, "format": "html"})),
    )
    .await;
    assert_eq!(preview.status, StatusCode::OK);

    // la ricevuta senza numero non si pubblica, nemmeno dal codice
    let receipt = call(
        &ctx,
        &admin,
        "GET",
        "/api/document-templates/ricevuta",
        None,
    )
    .await;
    let html = receipt.body["template"]["html"]
        .as_str()
        .unwrap()
        .replace("{{ receipt.number }}", "");
    let r = call(
        &ctx,
        &admin,
        "POST",
        "/api/document-templates/ricevuta/versions",
        Some(json!({"name": "Ricevuta", "paper": "a4", "parent_code": "carta-intestata", "html": html})),
    )
    .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert!(
        r.body["error"]["detail"]
            .as_str()
            .unwrap()
            .contains("receipt.number"),
        "{}",
        r.body
    );
}

/// Un modello proprio (il certificato per i crediti scolastici) con i campi da scrivere
/// all'emissione: anteprima con valori d'esempio, obbligatori controllati, valori fissati nel
/// documento; l'editor visivo conserva i campi.
#[laravel::test]
async fn campi_da_scrivere_all_emissione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let html = "<p>{{ person.full_name }} frequenta la {{ fields.classe }} della scuola {{ fields.scuola }}.</p>\
        <!-- testo: chiusura --><p>Cordiali saluti</p><!-- /testo -->\
        <p>{% if fields.dal %}Dal {{ fields.dal | date }}{% endif %}</p>";
    let fields = json!([
        {"key": "scuola", "label": "Nome della scuola", "kind": "text", "required": true},
        {"key": "classe", "label": "Classe", "kind": "text"},
        {"key": "dal", "label": "Iscritto dal", "kind": "date"}]);
    let bad = call(
        &ctx,
        &c,
        "POST",
        "/api/document-templates",
        Some(json!({"code": "crediti", "kind": "certificate",
        "name": "Certificato crediti", "paper": "a4", "html": html,
        "fields": [{"key": "Scuola!", "label": "x", "kind": "text"}]})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "template.invalid");
    let made = call(
        &ctx,
        &c,
        "POST",
        "/api/document-templates",
        Some(json!({"code": "crediti", "kind": "certificate",
        "name": "Certificato crediti", "paper": "a4", "html": html, "fields": fields})),
    )
    .await;
    assert_eq!(made.status, StatusCode::CREATED, "{}", made.body);
    assert_eq!(made.body["fields"][0]["key"], "scuola");
    let preview = call(
        &ctx,
        &c,
        "POST",
        "/api/document-templates/preview",
        Some(json!({"kind": "certificate",
        "paper": "a4", "html": html, "format": "html", "fields": fields})),
    )
    .await;
    assert!(String::from_utf8_lossy(&preview.raw).contains("[Nome della scuola]"));
    let list = call(&ctx, &c, "GET", "/api/document-templates", None).await;
    let summary = list
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["code"] == "crediti")
        .unwrap()
        .clone();
    assert_eq!(
        summary["issuable"], true,
        "gli attestati si emettono dalla scheda"
    );
    assert_eq!(summary["fields"].as_array().unwrap().len(), 3);

    let person = call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Sole"})),
    )
    .await
    .body["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let issue = |values: Value| {
        let (ctx, c, path) = (
            &ctx,
            c.clone(),
            format!("/api/persons/{person}/issued-documents"),
        );
        async move {
            call(
                ctx,
                &c,
                "POST",
                &path,
                Some(json!({"code": "crediti", "values": values})),
            )
            .await
        }
    };
    let missing = issue(json!({"classe": "3ª B"})).await;
    assert_eq!(missing.body["error"]["code"], "template.values_invalid");
    let unknown = issue(json!({"scuola": "Galilei", "voto": "10"})).await;
    assert_eq!(unknown.body["error"]["code"], "template.values_invalid");
    let wrong_date = issue(json!({"scuola": "Galilei", "dal": "ieri"})).await;
    assert_eq!(wrong_date.body["error"]["code"], "template.values_invalid");
    // l'anteprima prima di emettere: i dati della persona, i valori scritti, l'etichetta dei vuoti
    let preview = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{person}/issued-documents/preview"),
        Some(json!({"code": "crediti", "values": {"classe": "3ª B"}})),
    )
    .await;
    assert_eq!(preview.status, StatusCode::OK);
    let page = String::from_utf8_lossy(&preview.raw);
    assert!(
        page.contains("Leo Sole") && page.contains("3ª B") && page.contains("[Nome della scuola]"),
        "{page}"
    );
    let issued = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{person}/issued-documents"),
        None,
    )
    .await;
    assert_eq!(issued.body, json!([]), "l'anteprima non emette");
    let doc =
        issue(json!({"scuola": " Liceo Galilei ", "classe": "3ª B", "dal": "2025-09-15"})).await;
    assert_eq!(doc.status, StatusCode::CREATED, "{}", doc.body);

    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    let data = tenancy::run(tenant, async || {
        let data: Value = sql::query("select data from issued_document where id = $1")
            .bind(Uuid::parse_str(doc.body["id"].as_str().unwrap()).unwrap())
            .scalar_one()
            .await?;
        Ok::<_, laravel::Error>(data)
    })
    .await
    .unwrap();
    assert_eq!(
        data["fields"],
        json!({"scuola": "Liceo Galilei", "classe": "3ª B", "dal": "2025-09-15"})
    );

    // l'editor visivo cambia i testi e i campi restano; con `fields` li cambia
    let texts = call(
        &ctx,
        &c,
        "POST",
        "/api/document-templates/crediti/texts",
        Some(json!({"texts": [{"name": "chiusura", "html": "<p>Distinti saluti</p>"}]})),
    )
    .await;
    assert_eq!(texts.status, StatusCode::CREATED, "{}", texts.body);
    assert_eq!(texts.body["fields"].as_array().unwrap().len(), 3);
    let fewer = call(
        &ctx,
        &c,
        "POST",
        "/api/document-templates/crediti/texts",
        Some(
            json!({"texts": [], "fields": [{"key": "scuola", "label": "Scuola", "kind": "text"}]}),
        ),
    )
    .await;
    assert_eq!(
        fewer.body["fields"],
        json!([{"key": "scuola", "label": "Scuola", "kind": "text", "required": false}])
    );
}

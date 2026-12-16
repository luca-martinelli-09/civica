//! Struttura dell'ente: una parrocchia con il circolo NOI e una polisportiva con tre sezioni si
//! configurano dall'API, con codici stabili e controlli sui dati.

use crate::common::{login, send, setup};
use axum::http::StatusCode;
use serde_json::{Value, json};

#[laravel::test]
async fn parrocchia_con_circolo_e_sezioni(app: laravel::Application) {
    let ctx = setup(&app).await;
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let c = Some(cookie.as_str());
    let post =
        |path: &'static str, body: Value| send(&ctx.app, "POST", &ctx.a, path, c, Some(body));

    let parrocchia = post(
        "/api/legal-entities",
        json!({"code": "parrocchia", "name": "Parrocchia San Giorgio", "legal_form": "ecclesiastical",
               "ets_branch": true, "tax_code": "00743110157", "fiscal_year_start_month": 1}),
    )
    .await;
    assert_eq!(
        parrocchia.status,
        StatusCode::CREATED,
        "{}",
        parrocchia.body
    );
    let circolo = post(
        "/api/legal-entities",
        json!({"code": "circolo", "name": "Circolo NOI San Giorgio APS", "legal_form": "aps",
               "tax_code": "01234567897", "fiscal_year_start_month": 9,
               "registrations": [{"registry": "runts", "number": "000789", "since": "2022-03-01"}]}),
    )
    .await;
    assert_eq!(circolo.status, StatusCode::CREATED, "{}", circolo.body);
    let circolo = circolo.body["id"].as_str().unwrap().to_owned();

    let oratorio = post(
        "/api/unit-types",
        json!({"code": "oratory", "name": "Oratorio"}),
    )
    .await;
    let oratorio = oratorio.body["id"].as_str().unwrap().to_owned();
    for code in ["grest", "campi"] {
        let res = post(
            "/api/units",
            json!({"code": code, "name": code.to_uppercase(), "legal_entity_id": circolo,
                   "unit_type_id": oratorio, "active": true}),
        )
        .await;
        assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    }
    let season = post(
        "/api/seasons",
        json!({"code": "2026/27", "starts_on": "2026-09-01", "ends_on": "2027-08-31", "status": "open"}),
    )
    .await;
    assert_eq!(season.status, StatusCode::CREATED);

    let structure = send(&ctx.app, "GET", &ctx.a, "/api/structure", c, None).await;
    let b = &structure.body;
    assert_eq!(b["legal_entities"].as_array().unwrap().len(), 2);
    let noi = b["legal_entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["code"] == "circolo")
        .unwrap();
    assert_eq!(noi["registrations"][0]["number"], "000789");
    assert_eq!(b["units"].as_array().unwrap().len(), 2);
    assert!(
        b["legal_forms"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["code"] == "ecclesiastical")
    );

    // errori sui dati
    let err = |path: &'static str, body: Value| {
        let (ctx, c) = (&ctx, c);
        async move {
            send(&ctx.app, "POST", &ctx.a, path, c, Some(body))
                .await
                .body["error"]["code"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        }
    };
    let entity = |code: &str, tax: &str| json!({"code": code, "name": "X", "legal_form": "asd", "tax_code": tax, "fiscal_year_start_month": 1});
    assert_eq!(
        err(
            "/api/legal-entities",
            entity("Polisportiva A", "00743110157")
        )
        .await,
        "structure.code_invalid"
    );
    assert_eq!(
        err("/api/legal-entities", entity("pol", "00743110158")).await,
        "legal_entity.tax_code_invalid"
    );
    assert_eq!(
        err("/api/legal-entities", entity("parrocchia", "12345678903")).await,
        "structure.code_taken"
    );
    assert_eq!(
        err("/api/seasons", json!({"code": "x", "starts_on": "2027-01-01", "ends_on": "2026-01-01", "status": "draft"})).await,
        "structure.dates_invalid"
    );

    // un input non valido dice anche quali campi sono sbagliati, ciascuno col suo codice
    let invalid = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/seasons",
        c,
        Some(
            json!({"code": "", "starts_on": "2026-09-01", "ends_on": "domani", "status": "draft"}),
        ),
    )
    .await;
    assert_eq!(invalid.status, 400);
    assert_eq!(invalid.body["error"]["code"], "structure.name_required");
    assert_eq!(
        invalid.body["error"]["fields"],
        json!({"code": "structure.name_required", "ends_on": "request.invalid"})
    );

    // un altro ente non vede la struttura né usa le entità di A
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let other = send(
        &ctx.app,
        "GET",
        &ctx.b,
        "/api/structure",
        Some(&bruno),
        None,
    )
    .await;
    assert_eq!(other.body["legal_entities"].as_array().unwrap().len(), 0);
    let res = send(
        &ctx.app,
        "POST",
        &ctx.b,
        "/api/units",
        Some(&bruno),
        Some(json!({"code": "furto", "name": "Furto", "legal_entity_id": circolo, "active": true})),
    )
    .await;
    assert_eq!(res.status, StatusCode::NOT_FOUND);
}

#[laravel::test]
async fn vocabolario_per_ente_e_unita(app: laravel::Application) {
    let ctx = setup(&app).await;
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let c = Some(cookie.as_str());
    let entity = send(&ctx.app, "POST", &ctx.a, "/api/legal-entities", c,
        Some(json!({"code": "banda", "name": "Banda APS", "legal_form": "aps", "tax_code": "00743110157", "fiscal_year_start_month": 1}))).await;
    let scuola = send(&ctx.app, "POST", &ctx.a, "/api/units", c,
        Some(json!({"code": "scuola", "name": "Scuola di musica", "legal_entity_id": entity.body["id"], "active": true}))).await;
    let scuola = scuola.body["id"].as_str().unwrap().to_owned();
    let put = |body: Value| send(&ctx.app, "PUT", &ctx.a, "/api/terms", c, Some(body));

    assert_eq!(
        put(json!({"term": "participant", "singular": "Socio", "plural": "Soci"}))
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    put(json!({"section_id": scuola, "term": "participant", "singular": "Allievo", "plural": "Allievi"})).await;
    put(json!({"section_id": scuola, "term": "staff", "singular": "Maestro", "plural": "Maestri"}))
        .await;
    assert_eq!(
        put(json!({"term": "volo", "singular": "x", "plural": "y"}))
            .await
            .body["error"]["code"],
        "term.unknown"
    );

    let terms = send(&ctx.app, "GET", &ctx.a, "/api/terms", c, None).await;
    let list = terms.body.as_array().unwrap();
    assert_eq!(list.len(), 3);
    assert_eq!(
        (list[0]["section_id"].is_null(), list[0]["plural"].as_str()),
        (true, Some("Soci"))
    );

    // il risolutore dice da quale livello viene ogni termine
    let path = format!("/api/terms/resolved?section_id={scuola}");
    let resolved = send(&ctx.app, "GET", &ctx.a, &path, c, None).await;
    let find = |body: &Value, term: &str| {
        body.as_array()
            .unwrap()
            .iter()
            .find(|t| t["term"] == term)
            .unwrap()
            .clone()
    };
    let participant = find(&resolved.body, "participant");
    assert_eq!(
        (participant["plural"].as_str(), participant["own"].as_bool()),
        (Some("Allievi"), Some(true))
    );
    assert_eq!(participant["origin"]["level"], "unit");
    let offer = find(&resolved.body, "offer");
    assert!(
        offer["origin"].is_null() && offer["singular"].is_null(),
        "termine predefinito"
    );

    // vuoto = torna al termine dell'ente, e il risolutore lo dice
    put(json!({"section_id": scuola, "term": "participant", "singular": "", "plural": ""})).await;
    let resolved = send(&ctx.app, "GET", &ctx.a, &path, c, None).await;
    let participant = find(&resolved.body, "participant");
    assert_eq!(
        (participant["plural"].as_str(), participant["own"].as_bool()),
        (Some("Soci"), Some(false))
    );
    assert_eq!(participant["origin"]["level"], "tenant");
    let terms = send(&ctx.app, "GET", &ctx.a, "/api/terms", c, None).await;
    assert_eq!(terms.body.as_array().unwrap().len(), 2);
}

#[laravel::test]
async fn moduli_tolti_dal_menu(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let me = || async {
        send(&ctx.app, "GET", &ctx.a, "/api/me", Some(&c), None)
            .await
            .body["hidden_modules"]
            .clone()
    };
    assert_eq!(me().await, json!([]), "di partenza si vede tutto");
    let put = |hidden: Value| {
        send(
            &ctx.app,
            "PUT",
            &ctx.a,
            "/api/tenant/modules",
            Some(&c),
            Some(json!({"hidden": hidden})),
        )
    };
    assert_eq!(put(json!(["cash", "inventory"])).await.status, 204);
    assert_eq!(me().await, json!(["cash", "inventory"]));
    // il RASD serve solo agli enti sportivi: una APS lo spegne
    assert_eq!(put(json!(["rasd"])).await.status, 204);
    assert_eq!(me().await, json!(["rasd"]));
    let unknown = put(json!(["contabilita-segreta"])).await;
    assert_eq!(unknown.body["error"]["code"], "structure.module_unknown");
    // le detrazioni stanno nella scheda persona e fra le esportazioni: non c'è più una voce da spegnere
    let gone = put(json!(["deductions"])).await;
    assert_eq!(gone.body["error"]["code"], "structure.module_unknown");
    assert_eq!(put(json!([])).await.status, 204);
    assert_eq!(me().await, json!([]));
}

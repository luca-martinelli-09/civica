//! Inventario: beni singoli con codice e QR, stati e condizioni dagli elenchi dell'ente,
//! manutenzioni, articoli a quantità per taglia.

use crate::common::{login, setup};
use crate::offers::{call, ok, structure};
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::json;

#[laravel::test]
async fn clarinetti_e_giacche_per_taglia(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let options = ok(call(&ctx, &c, "GET", "/api/asset-options", None).await);
    assert_eq!(options["statuses"][1]["behavior"], "on_loan", "{options}");
    assert_eq!(options["loan_kinds"].as_array().unwrap().len(), 4);

    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-categories",
        Some(json!({"code": "clarinetti", "name": "Clarinetti", "mode": "item"})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/option-lists",
        Some(json!({"code": "taglie", "name": "Taglie",
        "items": [{"code": "46", "label": "46"}, {"code": "48", "label": "48"}]})),
    )
    .await);
    ok(call(&ctx, &c, "PUT", "/api/asset-categories",
        Some(json!({"code": "giacche", "name": "Giacche della divisa", "mode": "stock", "variant_list": "taglie"}))).await);

    let group = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-field-groups",
        Some(json!({"code": "bene", "name": "Dati del bene", "entity": "asset"})),
    )
    .await)["id"]
        .clone();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-fields",
        Some(json!({"group_id": group, "key": "marca",
        "label": "Marca", "type": "text", "privacy_class": "common"})),
    )
    .await);
    let asset = |name: &str, code: Option<&str>| {
        json!({"code": code, "name": name, "category": "clarinetti", "section_id": unit, "serial_number": "YCL-123",
               "location": "Armadio A", "status": "available", "condition": "good",
               "custom": {"marca": "Yamaha"}, "accessories": ["custodia", "bocchino"], "value_cents": 85000})
    };
    let first = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/assets",
        Some(asset("Clarinetto Yamaha", None)),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/assets",
        Some(asset("Clarinetto Buffet", None)),
    )
    .await);
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/assets",
        Some(asset("Doppione", Some("CLA-0001"))),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "asset.invalid", "codice già usato");
    let mut bad = asset("Rotto", None);
    bad["status"] = json!("sparito");
    let r = call(&ctx, &c, "POST", "/api/assets", Some(bad)).await;
    assert_eq!(
        r.body["error"]["code"], "asset.invalid",
        "stato fuori dall'elenco"
    );
    let mut bad = asset("Regalato", None);
    bad["acquisition"] = json!({"kind": "furto"});
    let r = call(&ctx, &c, "POST", "/api/assets", Some(bad)).await;
    assert_eq!(
        r.body["error"]["code"], "asset.invalid",
        "provenienza ignota"
    );
    let mut gift = asset("Regalato", Some("DONO-1"));
    gift["location"] = json!("Ufficio");
    gift["acquisition"] =
        json!({"kind": "donation", "supplier": "Famiglia Bianchi", "date": "2025-12-20"});
    let gift = ok(call(&ctx, &c, "POST", "/api/assets", Some(gift)).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let row = ok(call(&ctx, &c, "GET", &format!("/api/assets/{gift}"), None).await);
    assert_eq!(
        row["asset"]["acquisition"]["supplier"], "Famiglia Bianchi",
        "{row}"
    );

    let list =
        ok(call(&ctx, &c, "GET", "/api/assets?location=Armadio%20A", None).await)["items"].clone();
    let codes: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["code"].as_str().unwrap())
        .collect();
    assert_eq!(
        codes,
        ["CLA-0001", "CLA-0002"],
        "codici proposti dalla categoria"
    );

    // in blocco: lo stesso armadio, poi in riparazione; «consegnato» non si dà da qui
    let ids: Vec<serde_json::Value> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["id"].clone())
        .collect();
    let moved = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/assets/batch",
        Some(json!({"asset_ids": ids, "action": "location", "value": "Armadio B"})),
    )
    .await);
    assert_eq!(moved["done"], json!(ids));
    let repair = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/assets/batch",
        Some(json!({"asset_ids": [ids[0]], "action": "status", "value": "repair"})),
    )
    .await);
    assert_eq!(repair["done"], json!([ids[0]]));
    let lent = call(
        &ctx,
        &c,
        "POST",
        "/api/assets/batch",
        Some(json!({"asset_ids": ids, "action": "status", "value": "on_loan"})),
    )
    .await;
    assert_eq!(lent.body["error"]["code"], "asset.invalid");
    let back = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/assets/{}", ids[0].as_str().unwrap()),
        None,
    )
    .await);
    assert_eq!(
        (
            back["asset"]["location"].clone(),
            back["asset"]["status"].clone()
        ),
        (json!("Armadio B"), json!("repair"))
    );
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/assets/batch",
        Some(json!({"asset_ids": ids, "action": "status", "value": "available"})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/assets/batch",
        Some(json!({"asset_ids": ids, "action": "location", "value": "Armadio A"})),
    )
    .await);

    // la scheda dal QR, per codice
    let d = ok(call(&ctx, &c, "GET", "/api/assets/cla-0001", None).await);
    assert_eq!(d["asset"]["id"], first.as_str());
    assert!(
        d["url"]
            .as_str()
            .unwrap()
            .ends_with("/inventario/codice/CLA-0001")
    );
    assert!(d["qr_svg"].as_str().unwrap().contains("<svg"));
    ok(call(&ctx, &c, "POST", &format!("/api/assets/{first}/maintenance"),
        Some(json!({"done_on": "2026-10-01", "provider": "Liuteria Rossi", "cost_cents": 4500, "next_due": "2027-10-01"}))).await);
    let d = ok(call(&ctx, &c, "GET", &format!("/api/assets/{first}"), None).await);
    assert_eq!(d["maintenance"][0]["provider"], "Liuteria Rossi");
    assert_eq!(d["asset"]["next_due"], "2027-10-01");
    let labels = ok(call(
        &ctx,
        &c,
        "GET",
        "/api/asset-labels?location=Armadio%20A",
        None,
    )
    .await);
    assert_eq!(labels.as_array().unwrap().len(), 2);

    // giacche per taglia; una taglia fuori elenco no
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-stocks",
        Some(json!({"category": "giacche", "section_id": unit,
        "variant": "48", "location": "Magazzino", "quantity_total": 10})),
    )
    .await);
    let r = call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-stocks",
        Some(json!({"category": "giacche", "section_id": unit,
        "variant": "60", "quantity_total": 3})),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "asset.invalid");
    let r = call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-stocks",
        Some(json!({"category": "clarinetti", "section_id": unit,
        "quantity_total": 3})),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "asset.invalid",
        "i clarinetti sono beni singoli"
    );
    let stocks = ok(call(&ctx, &c, "GET", "/api/asset-stocks", None).await);
    assert_eq!(
        (
            stocks[0]["quantity_total"].as_i64(),
            stocks[0]["quantity_available"].as_i64()
        ),
        (Some(10), Some(10))
    );
    let r = call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-categories",
        Some(json!({"code": "giacche", "name": "Giacche", "mode": "item"})),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "asset.invalid",
        "una categoria con beni non cambia modo"
    );
}

#[laravel::test]
async fn chi_lascia_il_corso_col_clarinetto_e_negli_avvisi(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-categories",
        Some(json!({"code": "clarinetti", "name": "Clarinetti", "mode": "item"})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-categories",
        Some(json!({"code": "magliette", "name": "Magliette", "mode": "stock"})),
    )
    .await);
    let clarinet = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/assets",
        Some(json!({"name": "Clarinetto Yamaha",
        "category": "clarinetti", "section_id": unit, "status": "available", "condition": "good"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-stocks",
        Some(json!({"category": "magliette", "section_id": unit, "quantity_total": 3})),
    )
    .await);
    let stock = ok(call(&ctx, &c, "GET", "/api/asset-stocks", None).await)[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "clarinetto", "name": "Corso di clarinetto",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let teo = crate::offers::person(&ctx, &c, "Teo", "2014-01-01").await;
    let enrollment = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": teo})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let lend = |body: serde_json::Value| {
        let (ctx, c) = (&ctx, &c);
        async move { call(ctx, c, "POST", "/api/asset-loans", Some(body)).await }
    };
    let r = lend(json!({"asset_id": clarinet, "person_id": teo, "kind": "free_loan", "enrollment_id": enrollment,
        "due_on": "2099-06-30", "accessories": ["custodia", "bocchino"], "deposit_cents": 5000})).await;
    assert_eq!(r.status, 201, "{}", r.body);
    let loan = r.body["id"].as_str().unwrap().to_owned();
    let r = lend(json!({"asset_id": clarinet, "person_id": teo, "kind": "free_loan"})).await;
    assert_eq!(r.body["error"]["code"], "asset.on_loan");
    let d = ok(call(&ctx, &c, "GET", &format!("/api/assets/{clarinet}"), None).await);
    assert_eq!(d["asset"]["status"], "on_loan");
    assert!(
        d["asset"]["holder_name"]
            .as_str()
            .unwrap()
            .starts_with("Teo")
    );
    // le magliette: tre in tutto
    assert_eq!(
        lend(
            json!({"asset_stock_id": stock, "quantity": 2, "person_id": teo, "kind": "endowment"})
        )
        .await
        .status,
        201
    );
    let r = lend(
        json!({"asset_stock_id": stock, "quantity": 2, "person_id": teo, "kind": "endowment"}),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "asset.invalid", "ne resta una");

    // la cauzione è un addebito di Teo con natura deposito cauzionale
    let loans = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/asset-loans?open=true&person_id={teo}"),
        None,
    )
    .await);
    let mine = loans
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["id"] == loan.as_str())
        .unwrap()
        .clone();
    assert_eq!(
        (
            mine["deposit_cents"].as_i64(),
            mine["deposit_paid"].as_bool()
        ),
        (Some(5000), Some(false))
    );
    assert_eq!(mine["accessories"], json!(["custodia", "bocchino"]));
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{teo}/charges"),
        None,
    )
    .await);
    assert_eq!(
        charges[0]["revenue_name"], "Deposito cauzionale",
        "{charges}"
    );
    assert_eq!(
        ok(call(&ctx, &c, "GET", "/api/asset-loans?alerts=true", None).await),
        json!([])
    );

    // Teo lascia il corso: il clarinetto compare negli avvisi
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/enrollments/{enrollment}/withdrawal"),
        Some(json!({"reason": "Trasloco"})),
    )
    .await);
    let alerts = ok(call(&ctx, &c, "GET", "/api/asset-loans?alerts=true", None).await);
    let flagged: Vec<&serde_json::Value> = alerts
        .as_array()
        .unwrap()
        .iter()
        .filter(|l| l["id"] == loan.as_str())
        .collect();
    assert_eq!(flagged.len(), 1, "{alerts}");
    assert_eq!(flagged[0]["alerts"], json!(["left_course"]));
    // le magliette, senza iscrizione: anche loro, Teo non ha più corsi
    assert_eq!(alerts.as_array().unwrap().len(), 2, "{alerts}");

    // il verbale: con il servizio PDF è un PDF, senza 503
    let pdf = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/asset-loans/{loan}/pdf"),
        None,
    )
    .await;
    assert!(
        (pdf.status == 200 && pdf.raw.starts_with(b"%PDF")) || pdf.status == 503,
        "{} {}",
        pdf.status,
        pdf.body
    );
    assert_eq!(
        call(
            &ctx,
            &c,
            "POST",
            &format!("/api/asset-loans/{loan}/signature"),
            None
        )
        .await
        .status,
        204
    );

    // rientra danneggiato: torna disponibile, con la condizione nuova, e lascia gli avvisi
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/asset-loans/{loan}/return"),
        Some(json!({"condition_in": "damaged"})),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let d = ok(call(&ctx, &c, "GET", &format!("/api/assets/{clarinet}"), None).await);
    assert_eq!(
        (
            d["asset"]["status"].as_str(),
            d["asset"]["condition"].as_str()
        ),
        (Some("available"), Some("damaged"))
    );
    assert_eq!(d["loans"][0]["condition_in"], "damaged");
    assert_eq!(
        call(
            &ctx,
            &c,
            "POST",
            &format!("/api/asset-loans/{loan}/return"),
            Some(json!({}))
        )
        .await
        .status,
        404
    );
    let alerts = ok(call(&ctx, &c, "GET", "/api/asset-loans?alerts=true", None).await);
    assert!(
        alerts
            .as_array()
            .unwrap()
            .iter()
            .all(|l| l["id"] != loan.as_str())
    );
}

#[laravel::test]
async fn inventario_dell_armadio_col_telefono(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-categories",
        Some(json!({"code": "strumenti", "name": "Strumenti", "mode": "item"})),
    )
    .await);
    let mut ids = vec![];
    for (name, location) in [
        ("Clarinetto", "Armadio A"),
        ("Flauto", "Armadio A"),
        ("Tromba", "Armadio A"),
        ("Oboe", "Armadio A"),
        ("Sax", "Armadio B"),
    ] {
        ids.push(
            ok(call(
                &ctx,
                &c,
                "POST",
                "/api/assets",
                Some(json!({"name": name, "category": "strumenti",
            "section_id": unit, "location": location, "status": "available", "condition": "good"})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    // la tromba è in consegna: nell'armadio non c'è, ma non manca
    let teo = crate::offers::person(&ctx, &c, "Teo", "2012-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/asset-loans",
        Some(json!({"asset_id": ids[2], "person_id": teo, "kind": "free_loan"})),
    )
    .await);

    let session = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/inventory-sessions",
        Some(json!({"location": "Armadio A"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let scan = |code: &str, condition: Option<&str>| {
        let (ctx, c, path, body) = (
            &ctx,
            &c,
            format!("/api/inventory-sessions/{session}/scans"),
            json!({"code": code, "condition": condition}),
        );
        async move { ok(call(ctx, c, "POST", &path, Some(body)).await) }
    };
    assert_eq!(
        scan("https://ente.example.org/inventario/codice/str-0001", None).await["result"],
        "found"
    );
    assert_eq!(
        scan("STR-0002", Some("damaged")).await["result"],
        "changed",
        "condizione diversa"
    );
    assert_eq!(
        scan("STR-0005", None).await["result"],
        "changed",
        "registrato nell'armadio B"
    );
    assert_eq!(scan("XYZ-9", None).await["result"], "unregistered");
    let d = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/inventory-sessions/{session}"),
        None,
    )
    .await);
    let result = |d: &serde_json::Value, code: &str| {
        d["lines"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["code"] == code)
            .unwrap()["result"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    assert_eq!(result(&d, "STR-0004"), "pending");
    assert_eq!(result(&d, "STR-0003"), "on_loan");

    let closed = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/inventory-sessions/{session}/closure"),
        Some(json!({"apply_changes": true})),
    )
    .await);
    assert_eq!(result(&closed, "STR-0004"), "missing", "l'oboe manca");
    assert_eq!(result(&closed, "STR-0003"), "on_loan");
    assert_eq!(result(&closed, "STR-0001"), "found");
    assert_eq!(result(&closed, "XYZ-9"), "unregistered");
    // il sax ora risulta nell'armadio A, il flauto danneggiato
    let sax = ok(call(&ctx, &c, "GET", &format!("/api/assets/{}", ids[4]), None).await);
    assert_eq!(sax["asset"]["location"], "Armadio A");
    let flute = ok(call(&ctx, &c, "GET", &format!("/api/assets/{}", ids[1]), None).await);
    assert_eq!(flute["asset"]["condition"], "damaged");
    // chiuso, non si legge più
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/inventory-sessions/{session}/scans"),
        Some(json!({"code": "STR-0004"})),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "asset.invalid");
    let csv = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/inventory-sessions/{session}/report?format=csv"),
        None,
    )
    .await;
    let text = String::from_utf8_lossy(&csv.raw).to_string();
    assert!(
        text.contains("Mancante")
            && text.contains("Non registrato")
            && text.contains("In consegna"),
        "{text}"
    );
}

/// Corpo grezzo verso l'API; stato, tipo e byte della risposta.
async fn raw(
    ctx: &crate::common::Ctx,
    cookie: &str,
    method: &str,
    path: &str,
    body: &'static [u8],
) -> (axum::http::StatusCode, String, Vec<u8>) {
    use axum::body::Body;
    use axum::http::{Request, header};
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    let req = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, format!("{}.localhost", ctx.a))
        .header(header::COOKIE, cookie)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .body(Body::from(body))
        .unwrap();
    let res = ctx.app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let kind = res
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    (
        status,
        kind,
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
}

#[laravel::test]
async fn foto_e_fattura_del_clarinetto(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-categories",
        Some(json!({"code": "clarinetti", "name": "Clarinetti", "mode": "item"})),
    )
    .await);
    let asset = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/assets",
        Some(json!({"name": "Clarinetto Yamaha",
        "category": "clarinetti", "section_id": unit, "status": "available", "condition": "good"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    const PDF: &[u8] = b"%PDF-1.4\n%%EOF\n";
    let path = format!("/api/assets/{asset}/files");
    let (status, _, _) = raw(
        &ctx,
        &c,
        "POST",
        &format!("{path}?name=pagina.html"),
        b"<html></html>",
    )
    .await;
    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
    for (name, bytes) in [("foto.png", PNG), ("fattura.pdf", PDF)] {
        let (status, _, body) = raw(&ctx, &c, "POST", &format!("{path}?name={name}"), bytes).await;
        assert_eq!(
            status,
            axum::http::StatusCode::CREATED,
            "{}",
            String::from_utf8_lossy(&body)
        );
    }
    let files = ok(call(&ctx, &c, "GET", &path, None).await);
    assert_eq!(files.as_array().unwrap().len(), 2);
    let photo = files
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["file_name"] == "foto.png")
        .unwrap();
    assert_eq!(photo["content_type"], "image/png");
    let (status, kind, bytes) = raw(
        &ctx,
        &c,
        "GET",
        &format!("/api/asset-files/{}", photo["id"].as_str().unwrap()),
        b"",
    )
    .await;
    assert_eq!(
        (status, kind.as_str(), bytes.as_slice()),
        (axum::http::StatusCode::OK, "image/png", PNG)
    );
    let r = call(
        &ctx,
        &c,
        "DELETE",
        &format!("/api/asset-files/{}", photo["id"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(r.status, axum::http::StatusCode::NO_CONTENT);
    // un file di un bene non è un file di una cosa da fare
    let other = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/task-files/{}", files[0]["id"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(other.status, axum::http::StatusCode::NOT_FOUND);
    let other = call(
        &ctx,
        &c,
        "DELETE",
        &format!("/api/task-files/{}", files[0]["id"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(other.status, axum::http::StatusCode::NOT_FOUND);
    assert_eq!(
        ok(call(&ctx, &c, "GET", &path, None).await)
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[laravel::test]
async fn revisione_in_arrivo_ricordata_una_volta(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-categories",
        Some(json!({"code": "tube", "name": "Tube", "mode": "item"})),
    )
    .await);
    let asset = |name: &str| json!({"name": name, "category": "tube", "section_id": unit, "status": "available", "condition": "good"});
    let soon = ok(call(&ctx, &c, "POST", "/api/assets", Some(asset("Tuba Besson"))).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let later = ok(call(&ctx, &c, "POST", "/api/assets", Some(asset("Tuba Yamaha"))).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let today = app::tenancy::today_offline();
    for (id, days) in [(&soon, 7), (&later, 90)] {
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/assets/{id}/maintenance"),
            Some(json!({"done_on": today.to_string(),
            "outcome": "Pulizia", "next_due": (today + chrono::Duration::days(days)).to_string()})),
        )
        .await);
    }
    // conta l'ultima revisione registrata, non la data più lontana
    ok(call(&ctx, &c, "POST", &format!("/api/assets/{later}/maintenance"), Some(json!({"done_on": today.to_string(),
        "outcome": "Revisione anticipata", "next_due": (today + chrono::Duration::days(3)).to_string()}))).await);
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/assets/{later}/maintenance"),
        Some(json!({"done_on": today.to_string(),
        "outcome": "Rifatta", "next_due": (today + chrono::Duration::days(200)).to_string()})),
    )
    .await);
    let due = ok(call(&ctx, &c, "GET", "/api/assets?due=true", None).await)["items"].clone();
    let names: Vec<&str> = due
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a["name"].as_str())
        .collect();
    assert_eq!(names, ["Tuba Besson"]);

    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let mails = || async {
        tenancy::run(tenant, async || {
            sql::query(
                "select payload from message where template = 'asset-maintenance-due' and recipient = 'anna@example.org'")
                .scalar_all::<serde_json::Value>().await
        })
        .await
        .unwrap()
    };
    app::actions::inventory::send_maintenance_reminders()
        .await
        .unwrap();
    let sent = mails().await;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["count"], 1);
    assert!(
        sent[0]["list"].as_str().unwrap().contains("Tuba Besson"),
        "{}",
        sent[0]
    );
    app::actions::inventory::send_maintenance_reminders()
        .await
        .unwrap();
    assert_eq!(mails().await.len(), 1, "una volta sola");
}

#[laravel::test]
async fn clarinetto_rientrato_senza_custodia(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-categories",
        Some(json!({"code": "clarinetti", "name": "Clarinetti", "mode": "item"})),
    )
    .await);
    let clarinet = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/assets",
        Some(json!({"name": "Clarinetto Yamaha",
        "category": "clarinetti", "section_id": unit, "status": "available", "condition": "good"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let teo = crate::offers::person(&ctx, &c, "Teo", "2014-01-01").await;
    let loan = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/asset-loans",
        Some(json!({"asset_id": clarinet, "person_id": teo,
        "kind": "free_loan", "accessories": ["custodia", "bocchino"]})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/asset-loans/{loan}/return"),
        Some(json!({"missing_accessories": ["leggio"]})),
    )
    .await;
    assert_eq!(
        r.status,
        axum::http::StatusCode::BAD_REQUEST,
        "non era fra gli accessori"
    );
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/asset-loans/{loan}/return"),
        Some(json!({"missing_accessories": ["custodia"]})),
    )
    .await;
    assert_eq!(r.status, axum::http::StatusCode::NO_CONTENT, "{}", r.body);
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/assets/{clarinet}"), None).await);
    assert_eq!(
        detail["asset"]["status"], "available",
        "il bene è rientrato"
    );
    assert_eq!(
        detail["loans"][0]["accessories_missing"],
        json!(["custodia"])
    );
    let alerts = ok(call(&ctx, &c, "GET", "/api/asset-loans?alerts=true", None).await);
    let mine = alerts
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["id"] == loan.as_str())
        .unwrap();
    assert_eq!(mine["alerts"], json!(["missing_accessories"]));

    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/asset-loans/{loan}/accessory-returns"),
        Some(json!({"accessories": ["custodia"]})),
    )
    .await);
    let alerts = ok(call(&ctx, &c, "GET", "/api/asset-loans?alerts=true", None).await);
    assert!(
        !alerts
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["id"] == loan.as_str()),
        "niente più avvisi"
    );
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/asset-loans/{loan}/accessory-returns"),
        Some(json!({"accessories": ["custodia"]})),
    )
    .await;
    assert_eq!(
        r.status,
        axum::http::StatusCode::BAD_REQUEST,
        "già rientrata"
    );
}

#[laravel::test]
async fn clarinetto_passato_da_teo_a_ugo_coi_danni(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-categories",
        Some(json!({"code": "clarinetti", "name": "Clarinetti", "mode": "item"})),
    )
    .await);
    let clarinet = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/assets",
        Some(json!({"name": "Clarinetto Yamaha",
        "category": "clarinetti", "section_id": unit, "status": "available", "condition": "good"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let teo = crate::offers::person(&ctx, &c, "Teo", "2014-01-01").await;
    let ugo = crate::offers::person(&ctx, &c, "Ugo", "2015-01-01").await;
    let first = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/asset-loans",
        Some(json!({"asset_id": clarinet, "person_id": teo,
        "kind": "free_loan", "accessories": ["custodia", "bocchino"]})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/asset-loans/{first}/handover"),
        Some(json!({"person_id": teo})),
    )
    .await;
    assert_eq!(
        r.status,
        axum::http::StatusCode::BAD_REQUEST,
        "a sé stesso no"
    );
    let second = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/asset-loans/{first}/handover"),
        Some(json!({"person_id": ugo, "condition": "damaged"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/assets/{clarinet}"), None).await);
    assert_eq!(detail["asset"]["status"], "on_loan");
    let loans = detail["loans"].as_array().unwrap();
    let new = loans.iter().find(|l| l["id"] == second.as_str()).unwrap();
    let old = loans.iter().find(|l| l["id"] == first.as_str()).unwrap();
    assert_eq!(
        (new["holder_name"].as_str(), new["returned_on"].is_null()),
        (Some("Ugo Grest"), true)
    );
    assert_eq!(new["accessories"], json!(["custodia", "bocchino"]));
    assert_eq!(
        (old["returned_on"].is_null(), old["condition_in"].as_str()),
        (false, Some("damaged"))
    );

    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/asset-loans/{second}/damage"),
        Some(json!({"description": "", "amount_cents": 100})),
    )
    .await;
    assert_eq!(r.status, axum::http::StatusCode::BAD_REQUEST);
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/asset-loans/{second}/damage"),
        Some(json!({"description": "Chiave del mi piegata", "amount_cents": 3500})),
    )
    .await);
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ugo}/charges"),
        None,
    )
    .await);
    let damage = charges
        .as_array()
        .unwrap()
        .iter()
        .find(|ch| {
            ch["description"]
                .as_str()
                .is_some_and(|d| d.contains("Chiave del mi piegata"))
        })
        .unwrap();
    assert_eq!(damage["installments"][0]["amount_cents"], 3500, "{damage}");
}

#[laravel::test]
async fn la_famiglia_chiede_un_clarinetto(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-categories",
        Some(json!({"code": "clarinetti", "name": "Clarinetti", "mode": "item"})),
    )
    .await);
    let marta = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Marta", "last_name": "Fiori",
        "email": "marta.fiori@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let m = crate::portal::account_for(&ctx, &c, &marta, "marta.fiori@example.org").await;
    let cats = ok(call(&ctx, &m, "GET", "/api/portal/asset-categories", None).await);
    assert_eq!(cats[0]["code"], "clarinetti");
    let ask = json!({"person_id": marta, "category": "clarinetti", "note": "Inizia il corso a settembre"});
    ok(call(
        &ctx,
        &m,
        "POST",
        "/api/portal/loan-requests",
        Some(ask.clone()),
    )
    .await);
    let r = call(&ctx, &m, "POST", "/api/portal/loan-requests", Some(ask)).await;
    assert_eq!(
        r.body["error"]["code"], "asset.invalid",
        "una richiesta aperta alla volta"
    );
    let stranger = crate::offers::person(&ctx, &c, "Ugo", "2015-01-01").await;
    let r = call(
        &ctx,
        &m,
        "POST",
        "/api/portal/loan-requests",
        Some(json!({"person_id": stranger, "category": "clarinetti"})),
    )
    .await;
    assert_eq!(
        r.status,
        axum::http::StatusCode::NOT_FOUND,
        "solo per la sua famiglia"
    );

    let open = ok(call(&ctx, &c, "GET", "/api/loan-requests", None).await);
    assert_eq!(
        (
            open[0]["person_name"].as_str(),
            open[0]["category_name"].as_str()
        ),
        (Some("Marta Fiori"), Some("Clarinetti"))
    );
    let id = open[0]["id"].as_str().unwrap().to_owned();
    let r = call(
        &ctx,
        &m,
        "POST",
        &format!("/api/loan-requests/{id}/decision"),
        Some(json!({"status": "fulfilled"})),
    )
    .await;
    assert_eq!(
        r.status,
        axum::http::StatusCode::FORBIDDEN,
        "decide la segreteria"
    );
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/loan-requests/{id}/decision"),
        Some(json!({"status": "fulfilled", "note": "Ritiralo martedì in sede"})),
    )
    .await;
    assert_eq!(r.status, axum::http::StatusCode::NO_CONTENT);
    assert_eq!(
        ok(call(&ctx, &c, "GET", "/api/loan-requests", None).await),
        json!([])
    );
    let mine = ok(call(&ctx, &m, "GET", "/api/portal/loan-requests", None).await);
    assert_eq!(
        (
            mine[0]["status"].as_str(),
            mine[0]["decision_note"].as_str()
        ),
        (Some("fulfilled"), Some("Ritiralo martedì in sede"))
    );
}

#[laravel::test]
async fn kit_del_corso_da_consegnare(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/asset-categories",
        Some(json!({"code": "clarinetti", "name": "Clarinetti", "mode": "item"})),
    )
    .await);
    let clarinet = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/assets",
        Some(json!({"name": "Clarinetto Yamaha",
        "category": "clarinetti", "section_id": unit, "status": "available", "condition": "good"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let offer = ok(call(&ctx, &c, "POST", "/api/offers", Some(json!({"code": "corso-clarinetto",
        "name": "Corso di clarinetto", "offer_type_id": kind, "section_id": unit, "status": "published"}))).await)["id"]
        .as_str().unwrap().to_owned();
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/loan-kit"),
        Some(json!({"categories": ["trombe"]})),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "offer.invalid");
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/loan-kit"),
        Some(json!({"categories": ["clarinetti"]})),
    )
    .await;
    assert_eq!(r.status, axum::http::StatusCode::NO_CONTENT);
    let teo = crate::offers::person(&ctx, &c, "Teo", "2014-01-01").await;
    let ugo = crate::offers::person(&ctx, &c, "Ugo", "2015-01-01").await;
    for p in [&teo, &ugo] {
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": p})),
        )
        .await);
    }
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/asset-loans",
        Some(json!({"asset_id": clarinet, "person_id": teo, "kind": "free_loan"})),
    )
    .await);
    let pending = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/offers/{offer}/loan-kit/pending"),
        None,
    )
    .await);
    assert_eq!(pending.as_array().unwrap().len(), 1, "{pending}");
    assert_eq!(
        (
            pending[0]["person_name"].as_str(),
            pending[0]["missing"].clone()
        ),
        (Some("Ugo Grest"), json!(["Clarinetti"]))
    );
    let yaml =
        String::from_utf8(call(&ctx, &c, "GET", "/api/config/export", None).await.raw).unwrap();
    assert!(
        yaml.contains("loan_kit:\n    - clarinetti")
            || yaml.contains("loan_kit:\n  - clarinetti")
            || yaml.contains("- clarinetti"),
        "{yaml}"
    );
}

/// Campi personalizzati dei beni: un gruppo per tutte le categorie, uno per una sola.
#[laravel::test]
async fn campi_dei_beni_per_categoria(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    for code in ["clarinetti", "leggii"] {
        ok(call(
            &ctx,
            &c,
            "PUT",
            "/api/asset-categories",
            Some(json!({"code": code, "name": code, "mode": "item"})),
        )
        .await);
    }
    let group = |code: &str, category: Option<&str>| json!({"code": code, "name": code, "entity": "asset", "asset_category": category});
    let all = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-field-groups",
        Some(group("bene", None)),
    )
    .await)["id"]
        .clone();
    let cla = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-field-groups",
        Some(group("strumento", Some("clarinetti"))),
    )
    .await)["id"]
        .clone();
    let r = call(&ctx, &c, "POST", "/api/custom-field-groups",
        Some(json!({"code": "sbagliato", "name": "x", "entity": "person", "asset_category": "clarinetti"}))).await;
    assert_eq!(
        r.body["error"]["code"], "custom.value_invalid",
        "categoria solo sui beni"
    );
    for (g, key) in [(&all, "marca"), (&cla, "tonalita")] {
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/custom-fields",
            Some(json!({"group_id": g, "key": key,
            "label": key, "type": "text", "privacy_class": "common"})),
        )
        .await);
    }
    let groups = ok(call(&ctx, &c, "GET", "/api/custom-fields?entity=asset", None).await);
    assert_eq!(groups[1]["asset_category"], "clarinetti", "{groups}");

    let asset = |category: &str, custom: serde_json::Value| {
        json!({"name": "Bene", "category": category, "section_id": unit, "status": "available",
               "condition": "good", "custom": custom, "accessories": [" custodia ", ""]})
    };
    let id = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/assets",
        Some(asset(
            "clarinetti",
            json!({"marca": "Yamaha", "tonalita": "Sib"}),
        )),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/assets",
        Some(asset("leggii", json!({"tonalita": "Sib"}))),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "custom.value_invalid",
        "campo di un'altra categoria"
    );
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/assets",
        Some(asset("leggii", json!({"colore": "nero"}))),
    )
    .await;
    assert_eq!(r.status, 403, "campo che non c'è");

    // la modifica cambia solo i campi mandati; null toglie il valore
    let mut change = asset("clarinetti", json!({"marca": null}));
    change["code"] = json!("CLA-0001");
    ok(call(&ctx, &c, "PUT", &format!("/api/assets/{id}"), Some(change)).await);
    let row = ok(call(&ctx, &c, "GET", &format!("/api/assets/{id}"), None).await);
    assert_eq!(row["asset"]["custom"], json!({"tonalita": "Sib"}), "{row}");
    assert_eq!(row["asset"]["accessories"], json!(["custodia"]));
}

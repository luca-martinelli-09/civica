//! La revisione obbligatoria nel portale: chi accede rivede i consensi mai espressi, quelli di una
//! versione precedente e (per sé) quelli dati solo dal tutore; la segreteria chiede di rivedere i
//! dati, dalla scheda o in massa, e la conferma dal portale chiude la richiesta.

use crate::common::{login, send, setup};
use crate::offers::{call, ok, person};
use crate::portal::account_for;
use serde_json::{Value, json};

fn code(r: &crate::common::Resp) -> &str {
    r.body["error"]["code"].as_str().unwrap_or_default()
}

/// I tipi dei consensi da rivedere di ogni persona, in ordine.
fn kinds(review: &Value) -> Vec<(String, Vec<String>)> {
    review
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["person"]["first_name"].as_str().unwrap().to_owned(),
                r["consents"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|c| c["kind"].as_str().unwrap().to_owned())
                    .collect(),
            )
        })
        .collect()
}

fn pair(name: &str, kinds: &[&str]) -> (String, Vec<String>) {
    (
        name.to_owned(),
        kinds.iter().map(|k| (*k).to_owned()).collect(),
    )
}

#[laravel::test]
async fn revisione_di_consensi_e_dati(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let new_person = async |first: &str, birth: &str, email: &str| {
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/persons",
            Some(json!({"first_name": first, "last_name": "Bassi", "birth_date": birth, "email": email})),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let mom = new_person("Marta", "1984-05-05", "marta.bassi@example.org").await;
    let teen = new_person("Gaia", "2009-03-03", "gaia.bassi@example.org").await;
    let kid = person(&ctx, &c, "Teo", "2016-01-01").await;
    let nephew = person(&ctx, &c, "Lia", "2017-01-01").await;
    let stranger = person(&ctx, &c, "Ugo", "1990-01-01").await;
    let guard = |ward: &str, full: bool| {
        json!({"guardian_id": mom, "ward_id": ward, "kind": if full { "parent" } else { "other" },
            "can_view": true, "can_enroll": full, "can_pay": full, "receives_communications": full, "can_sign": full})
    };
    for body in [guard(&kid, true), guard(&nephew, false), guard(&teen, true)] {
        ok(call(&ctx, &c, "POST", "/api/guardianships", Some(body)).await);
    }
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
    let publish = async |kind: &str, version: &str| {
        let id = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/notices",
            Some(json!({"legal_entity_id": entity, "kind": kind,
            "version": version, "locale": "it", "title": kind, "body": "Testo.", "self_consent_age": 14,
            "guardian_signature_rule": "one"})),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let path = format!("/api/notices/{id}/publication");
        ok(call(&ctx, &c, "POST", &path, None).await);
        id
    };
    let images = publish("images", "1").await;
    let privacy = publish("privacy", "1").await;

    // la segreteria registra per Gaia (che ormai decide da sé) solo il consenso della mamma
    for notice in [&images, &privacy] {
        let body = json!({"notice_id": notice, "granted": true, "given_by_person_id": mom});
        let path = format!("/api/persons/{teen}/consents");
        ok(call(&ctx, &c, "POST", &path, Some(body)).await);
    }

    let marta = account_for(&ctx, &c, &mom, "marta.bassi@example.org").await;
    let review = async |who: &str| ok(call(&ctx, who, "GET", "/api/portal/review", None).await);
    let confirm = async |who: &str, person: &str, consents: Value| {
        let path = format!("/api/portal/people/{person}/review");
        call(
            &ctx,
            who,
            "POST",
            &path,
            Some(json!({ "consents": consents })),
        )
        .await
    };

    // nessun atto: lei per sé, Teo come tutore che firma; Lia (senza firma) no, Gaia decide da sé
    let r = review(&marta).await;
    assert_eq!(
        kinds(&r),
        [
            pair("Marta", &["images", "privacy"]),
            pair("Teo", &["images", "privacy"])
        ],
        "{r}"
    );
    assert_eq!(r[0]["person"]["relation"], "self");
    assert_eq!(r[0]["requests"], json!([]));

    // incompleta, obbligatorio rifiutato, informativa che non c'entra: 400 sul campo
    let only_images = json!([{"notice_id": images, "granted": false}]);
    let r = confirm(&marta, &mom, only_images).await;
    assert_eq!(
        (r.status.as_u16(), code(&r)),
        (400, "review.consent_missing")
    );
    assert_eq!(
        r.body["error"]["fields"],
        json!({ format!("consents.{privacy}"): "review.consent_missing" })
    );
    let refused =
        json!([{"notice_id": images, "granted": true}, {"notice_id": privacy, "granted": false}]);
    let r = confirm(&marta, &mom, refused).await;
    assert_eq!((r.status.as_u16(), code(&r)), (400, "consent.required"));
    let other = json!([{"notice_id": uuid::Uuid::new_v4(), "granted": true}]);
    let r = confirm(&marta, &mom, other).await;
    assert_eq!(
        (r.status.as_u16(), code(&r)),
        (400, "review.consent_unexpected")
    );
    // fuori dalla famiglia non esiste
    let r = confirm(&marta, &stranger, json!([])).await;
    assert_eq!(r.status, 404);

    // tutto a posto: lei (il no alle immagini vale come scelta), poi Teo
    let answers =
        json!([{"notice_id": images, "granted": false}, {"notice_id": privacy, "granted": true}]);
    assert_eq!(confirm(&marta, &mom, answers).await.status, 204);
    assert_eq!(
        kinds(&review(&marta).await),
        [pair("Teo", &["images", "privacy"])]
    );
    let answers =
        json!([{"notice_id": images, "granted": true}, {"notice_id": privacy, "granted": true}]);
    assert_eq!(confirm(&marta, &kid, answers).await.status, 204);
    assert_eq!(review(&marta).await, json!([]));

    // Gaia ha solo il consenso della mamma: lo conferma lei
    let gaia = account_for(&ctx, &c, &teen, "gaia.bassi@example.org").await;
    let r = review(&gaia).await;
    assert_eq!(kinds(&r), [pair("Gaia", &["images", "privacy"])]);
    assert_eq!(r[0]["consents"][0]["status"], "to_confirm");
    let answers =
        json!([{"notice_id": images, "granted": true}, {"notice_id": privacy, "granted": true}]);
    assert_eq!(confirm(&gaia, &teen, answers).await.status, 204);
    assert_eq!(review(&gaia).await, json!([]));

    // una versione nuova dell'informativa: tutti di nuovo, solo per quella
    let privacy2 = publish("privacy", "2").await;
    assert_eq!(
        kinds(&review(&marta).await),
        [pair("Marta", &["privacy"]), pair("Teo", &["privacy"])]
    );

    // la segreteria chiede di rivedere i dati: motivo obbligatorio, una sola aperta
    let reviews = |p: &str| format!("/api/persons/{p}/data-reviews");
    let r = call(
        &ctx,
        &c,
        "POST",
        &reviews(&mom),
        Some(json!({"reason": "  "})),
    )
    .await;
    assert_eq!(
        (r.status.as_u16(), code(&r)),
        (400, "data_review.reason_invalid")
    );
    assert_eq!(
        r.body["error"]["fields"],
        json!({"reason": "data_review.reason_invalid"})
    );
    let long = "x".repeat(1001);
    let r = call(
        &ctx,
        &c,
        "POST",
        &reviews(&mom),
        Some(json!({ "reason": long })),
    )
    .await;
    assert_eq!(r.status, 400);
    let body = Some(json!({"reason": " Controlla l'indirizzo "}));
    let request = ok(call(&ctx, &c, "POST", &reviews(&mom), body.clone()).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = call(&ctx, &c, "POST", &reviews(&mom), body).await;
    assert_eq!(
        (r.status.as_u16(), code(&r)),
        (409, "data_review.open_exists")
    );
    let one = format!("{}/{request}", reviews(&mom));
    let fixed = Some(json!({"reason": "Controlla l'indirizzo nuovo"}));
    assert_eq!(call(&ctx, &c, "PATCH", &one, fixed).await.status, 204);
    let list = ok(call(&ctx, &c, "GET", &reviews(&mom), None).await);
    assert_eq!(list["reachable"], true);
    assert_eq!(list["items"][0]["reason"], "Controlla l'indirizzo nuovo");
    assert_eq!(list["items"][0]["completed_at"], Value::Null);
    assert!(list["items"][0]["created_by"].is_string(), "{list}");
    // di un'altra persona non c'è
    let elsewhere = format!("{}/{request}", reviews(&kid));
    assert_eq!(call(&ctx, &c, "DELETE", &elsewhere, None).await.status, 404);

    // chi non vede il portale: si avvisa; Lia (tutela senza iscrizione) nemmeno
    for p in [&stranger, &nephew] {
        let list = ok(call(&ctx, &c, "GET", &reviews(p), None).await);
        assert_eq!(list["reachable"], false, "{p}");
    }
    assert_eq!(
        ok(call(&ctx, &c, "GET", &reviews(&kid), None).await)["reachable"],
        true
    );
    // la richiesta su Lia non arriva alla mamma, che non ne può cambiare i dati
    let body = Some(json!({"reason": "Controlla"}));
    ok(call(&ctx, &c, "POST", &reviews(&nephew), body).await);

    // nel portale: la richiesta col motivo, e la conferma la chiude
    let r = review(&marta).await;
    assert_eq!(
        kinds(&r),
        [pair("Marta", &["privacy"]), pair("Teo", &["privacy"])]
    );
    assert_eq!(r[0]["editable"], true);
    assert_eq!(r[0]["requests"][0]["reason"], "Controlla l'indirizzo nuovo");
    let answers = json!([{"notice_id": privacy2, "granted": true}]);
    assert_eq!(confirm(&marta, &mom, answers.clone()).await.status, 204);
    let list = ok(call(&ctx, &c, "GET", &reviews(&mom), None).await);
    assert!(list["items"][0]["completed_at"].is_string(), "{list}");
    assert_eq!(list["items"][0]["completed_by"], "Marta Bassi");
    // confermata: resta, non si cambia né si toglie
    let r = call(&ctx, &c, "PATCH", &one, Some(json!({"reason": "Altro"}))).await;
    assert_eq!((r.status.as_u16(), code(&r)), (409, "data_review.closed"));
    let r = call(&ctx, &c, "DELETE", &one, None).await;
    assert_eq!((r.status.as_u16(), code(&r)), (409, "data_review.closed"));
    assert_eq!(confirm(&marta, &kid, answers.clone()).await.status, 204);
    assert_eq!(review(&marta).await, json!([]));

    // solo i dati, senza consensi da rivedere: si conferma con un elenco vuoto
    ok(call(
        &ctx,
        &c,
        "POST",
        &reviews(&kid),
        Some(json!({"reason": "Taglia"})),
    )
    .await);
    let r = review(&marta).await;
    assert_eq!(kinds(&r), [pair("Teo", &[])]);
    assert_eq!(confirm(&marta, &kid, json!([])).await.status, 204);
    assert_eq!(review(&marta).await, json!([]));

    // in massa: chi non vede il portale si salta; l'annullo salta chi ha già confermato
    let bulk = |body: Value| {
        let (ctx, c) = (&ctx, c.clone());
        async move { ok(call(ctx, &c, "POST", "/api/bulk-changes", Some(body)).await) }
    };
    let item = |v: &Value, id: &str| {
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == id)
            .unwrap()
            .clone()
    };
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/bulk-changes",
        Some(json!({"entity": "persons", "action": "request_review", "ids": [mom], "values": {}})),
    )
    .await;
    assert_eq!(code(&r), "data_review.reason_invalid");
    let preview = bulk(json!({"entity": "persons", "action": "request_review",
        "ids": [mom, kid, stranger, nephew], "values": {"reason": "Nuova stagione"}}))
    .await;
    assert_eq!(
        item(&preview, &stranger)["reason"],
        "data_review.unreachable"
    );
    // Lia ha già la sua richiesta aperta, ma il motivo cambia: nemmeno lei si vede nel portale
    assert_eq!(item(&preview, &nephew)["reason"], "data_review.unreachable");
    assert_eq!(item(&preview, &mom)["before"], Value::Null);
    assert_eq!(item(&preview, &mom)["after"], "Nuova stagione");
    assert_eq!(preview["changed"], 2, "{preview}");
    let change = preview["id"].as_str().unwrap().to_owned();
    let run = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/bulk-changes/{change}/run"),
        None,
    )
    .await);
    assert_eq!(run["changed"], 2, "{run}");
    let r = review(&marta).await;
    assert_eq!(r[0]["requests"][0]["reason"], "Nuova stagione");
    assert_eq!(r[1]["requests"][0]["reason"], "Nuova stagione");
    // lo stesso motivo di nuovo: già così
    let again = bulk(json!({"entity": "persons", "action": "request_review",
        "ids": [mom], "values": {"reason": "Nuova stagione"}}))
    .await;
    assert_eq!(item(&again, &mom)["reason"], "bulk.unchanged");
    // la mamma conferma; l'annullo toglie solo quella di Teo
    assert_eq!(confirm(&marta, &mom, json!([])).await.status, 204);
    let undo = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/bulk-changes/{change}/reversal"),
        None,
    )
    .await);
    assert_eq!(item(&undo, &mom)["reason"], "bulk.changed", "{undo}");
    assert_eq!(item(&undo, &kid)["outcome"], "undone");
    assert_eq!(review(&marta).await, json!([]));
    let kid_list = ok(call(&ctx, &c, "GET", &reviews(&kid), None).await);
    assert!(
        kid_list["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["completed_at"].is_string()),
        "{kid_list}"
    );

    // nelle query: chi ha una richiesta aperta (Lia)
    let open =
        ok(call(&ctx, &c, "GET", "/api/persons?data_review_open=true", None).await).to_string();
    assert!(open.contains(&nephew) && !open.contains(&mom), "{open}");

    // un altro ente non le vede
    let b = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let r = send(&ctx.app, "GET", &ctx.b, &reviews(&mom), Some(&b), None).await;
    assert_eq!(r.status, 404);
}

/// Gli avvisi partiti per una richiesta di revisione: destinatario e payload.
async fn sent(ctx: &crate::common::Ctx) -> Vec<(String, Value)> {
    let tenant = ctx.tenant(&ctx.a).await;
    app::tenancy::run(tenant, async || {
        app::sql::Fetch::all(app::sql::query(
            "select recipient, payload from message
              where template = 'data-review' and status = 'queued' order by queued_at, id",
        ))
        .await
    })
    .await
    .unwrap()
}

#[laravel::test]
async fn avviso_facoltativo_della_richiesta(app: laravel::Application) {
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
        Some(
            json!({"first_name": "Marta", "last_name": "Bassi", "birth_date": "1984-05-05",
            "email": "marta.bassi@example.org"}),
        ),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kid = person(&ctx, &c, "Teo", "2016-01-01").await;
    let stranger = person(&ctx, &c, "Ugo", "1990-01-01").await;
    let body = json!({"guardian_id": mom, "ward_id": kid, "kind": "parent", "can_view": true,
        "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true});
    ok(call(&ctx, &c, "POST", "/api/guardianships", Some(body)).await);
    account_for(&ctx, &c, &mom, "marta.bassi@example.org").await;
    let reviews = |p: &str| format!("/api/persons/{p}/data-reviews");

    // di serie nessun avviso
    let r = ok(call(
        &ctx,
        &c,
        "POST",
        &reviews(&mom),
        Some(json!({"reason": "Indirizzo"})),
    )
    .await);
    assert_eq!(r["notified"], false);
    assert!(sent(&ctx).await.is_empty());
    let one = format!("{}/{}", reviews(&mom), r["id"].as_str().unwrap());
    assert_eq!(call(&ctx, &c, "DELETE", &one, None).await.status, 204);

    // Teo non ha account: l'avviso va alla mamma, col motivo e il link alla revisione
    let body = Some(json!({"reason": "Taglia della divisa", "notify": true}));
    let r = ok(call(&ctx, &c, "POST", &reviews(&kid), body).await);
    assert_eq!(r["notified"], true);
    let mail = sent(&ctx).await;
    assert_eq!(mail.len(), 1, "{mail:?}");
    assert_eq!(mail[0].0, "marta.bassi@example.org");
    assert_eq!(mail[0].1["own"], "no");
    assert_eq!(mail[0].1["person"], "Teo Grest");
    assert_eq!(mail[0].1["reason"], "Taglia della divisa");
    assert!(
        mail[0].1["link"]
            .as_str()
            .unwrap()
            .ends_with("/portale/revisione"),
        "{mail:?}"
    );
    // cambiare il motivo non avvisa di nuovo
    let one = format!("{}/{}", reviews(&kid), r["id"].as_str().unwrap());
    let fixed = Some(json!({"reason": "Taglia", "notify": true}));
    assert_eq!(call(&ctx, &c, "PATCH", &one, fixed).await.status, 204);
    assert_eq!(sent(&ctx).await.len(), 1);
    // nessuno da avvisare: la richiesta c'è lo stesso
    let body = Some(json!({"reason": "Indirizzo", "notify": true}));
    let r = ok(call(&ctx, &c, "POST", &reviews(&stranger), body).await);
    assert_eq!(r["notified"], false);
    assert!(r["id"].is_string());

    // in massa: l'avviso parte all'esecuzione, non all'anteprima
    let bulk = async |reason: &str| {
        let body = json!({"entity": "persons", "action": "request_review", "ids": [mom],
            "values": {"reason": reason, "notify": true}});
        let before = sent(&ctx).await.len();
        let preview = ok(call(&ctx, &c, "POST", "/api/bulk-changes", Some(body)).await);
        assert_eq!(sent(&ctx).await.len(), before, "{preview}");
        let change = preview["id"].as_str().unwrap().to_owned();
        let path = format!("/api/bulk-changes/{change}/run");
        let run = ok(call(&ctx, &c, "POST", &path, None).await);
        assert_eq!(run["changed"], 1, "{run}");
        run["items"][0].clone()
    };
    let item = bulk("Nuova stagione").await;
    assert_eq!(
        (item["outcome"].as_str(), item["reason"].as_str()),
        (Some("applied"), None)
    );
    let mail = sent(&ctx).await;
    assert_eq!(mail.len(), 2, "{mail:?}");
    assert_eq!(mail[1].1["own"], "yes");
    assert_eq!(mail[1].1["reason"], "Nuova stagione");
    // notify che non è un sì o un no
    let body = json!({"entity": "persons", "action": "request_review", "ids": [mom],
        "values": {"reason": "Altro", "notify": "sì"}});
    let r = call(&ctx, &c, "POST", "/api/bulk-changes", Some(body)).await;
    assert_eq!(code(&r), "bulk.values_invalid");

    // la mamma spegne le email: la richiesta si apre, ma nessuno è avvisato
    let channels = format!("/api/persons/{mom}/notification-channels");
    let off = Some(json!({"email": false, "telegram": false}));
    assert_eq!(call(&ctx, &c, "PUT", &channels, off).await.status, 204);
    let item = bulk("Controlla il telefono").await;
    assert_eq!(item["outcome"], "applied");
    assert_eq!(item["reason"], "data_review.not_notified");
    assert_eq!(sent(&ctx).await.len(), 2);
    let list = ok(call(&ctx, &c, "GET", &reviews(&mom), None).await);
    assert_eq!(list["items"][0]["reason"], "Controlla il telefono");
}

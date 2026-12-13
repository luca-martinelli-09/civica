//! Tipi di consenso dell'ente: i cinque di sempre senza preparare nulla, quelli aggiunti, le
//! modifiche (nome, obbligatorio, archiviazione), i codici rifiutati, l'isolamento per ente e
//! l'audit.

use crate::common::{Ctx, login, send, setup};
use crate::offerte::{person, structure};
use app::sql::{self, Fetch as _};
use app::tenancy;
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

async fn anna(ctx: &Ctx) -> String {
    login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap()
}

async fn kinds(ctx: &Ctx, c: &str) -> Vec<Value> {
    ok(call(ctx, c, "GET", "/api/consent-kinds", None).await)
        .as_array()
        .unwrap()
        .clone()
}

fn find<'a>(list: &'a [Value], code: &str) -> &'a Value {
    list.iter().find(|k| k["code"] == code).unwrap()
}

fn giornali() -> Value {
    json!({"code": "giornali", "name": "Foto sui giornali locali", "required": true})
}

#[laravel::test]
async fn elenco_di_partenza(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let list = kinds(&ctx, &c).await;
    let codes: Vec<&str> = list.iter().map(|k| k["code"].as_str().unwrap()).collect();
    assert_eq!(
        codes,
        [
            "privacy",
            "images",
            "regulation",
            "marketing",
            "code_of_conduct"
        ]
    );
    let required: Vec<bool> = list
        .iter()
        .map(|k| k["required"].as_bool().unwrap())
        .collect();
    assert_eq!(required, [true, false, true, false, false]);
    for k in &list {
        assert_eq!(k["builtin"], true);
        assert_eq!(k["archived"], false);
        assert_eq!(k["name"], Value::Null);
    }
}

#[laravel::test]
async fn tipo_aggiunto_rinominato_archiviato(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let created = call(&ctx, &c, "POST", "/api/consent-kinds", Some(giornali())).await;
    assert_eq!(created.status, 201, "{}", created.body);
    let list = kinds(&ctx, &c).await;
    assert_eq!(list.len(), 6);
    assert_eq!(
        list[5],
        json!({"code": "giornali", "name": "Foto sui giornali locali", "required": true,
            "builtin": false, "archived": false})
    );

    let change = call(
        &ctx,
        &c,
        "PUT",
        "/api/consent-kinds/giornali",
        Some(json!({"name": "Foto sui giornali", "required": false, "archived": true})),
    )
    .await;
    assert_eq!(change.status, 204, "{}", change.body);
    assert_eq!(
        kinds(&ctx, &c).await[5],
        json!({"code": "giornali", "name": "Foto sui giornali", "required": false,
            "builtin": false, "archived": true})
    );

    let missing = call(
        &ctx,
        &c,
        "PUT",
        "/api/consent-kinds/inesistente",
        Some(json!({"name": "Altro", "required": false, "archived": false})),
    )
    .await;
    assert_eq!(missing.status, 404, "{}", missing.body);
}

#[laravel::test]
async fn tipi_di_sempre_modificabili(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let put = |name: &str| json!({"name": name, "required": false, "archived": false});
    let r = call(
        &ctx,
        &c,
        "PUT",
        "/api/consent-kinds/regulation",
        Some(put("Regolamento interno")),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let list = kinds(&ctx, &c).await;
    assert_eq!(list.len(), 5);
    let regulation = find(&list, "regulation");
    assert_eq!(regulation["name"], "Regolamento interno");
    assert_eq!(regulation["required"], false);
    assert_eq!(regulation["builtin"], true);

    // nome vuoto: torna la traduzione
    let r = call(
        &ctx,
        &c,
        "PUT",
        "/api/consent-kinds/regulation",
        Some(put("")),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let list = kinds(&ctx, &c).await;
    assert_eq!(find(&list, "regulation")["name"], Value::Null);
    assert_eq!(find(&list, "regulation")["required"], false);
}

#[laravel::test]
async fn codici_rifiutati(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let post = |code: &str, name: &str| json!({"code": code, "name": name, "required": false});
    let code_of = |r: crate::common::Resp, status: u16| {
        assert_eq!(r.status, status, "{}", r.body);
        r.body["error"]["code"].as_str().unwrap().to_owned()
    };

    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/consent-kinds",
        Some(post("privacy", "Privacy")),
    )
    .await;
    assert_eq!(code_of(r, 409), "consent_kind.code_taken");
    ok(call(&ctx, &c, "POST", "/api/consent-kinds", Some(giornali())).await);
    let r = call(&ctx, &c, "POST", "/api/consent-kinds", Some(giornali())).await;
    assert_eq!(code_of(r, 409), "consent_kind.code_taken");
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/consent-kinds",
        Some(post("Giornali Locali", "Giornali")),
    )
    .await;
    assert_eq!(code_of(r, 400), "consent_kind.invalid");
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/consent-kinds",
        Some(post("radio", "  ")),
    )
    .await;
    assert_eq!(code_of(r, 400), "consent_kind.invalid");
    let r = call(
        &ctx,
        &c,
        "PUT",
        "/api/consent-kinds/giornali",
        Some(json!({"name": "", "required": false, "archived": false})),
    )
    .await;
    assert_eq!(code_of(r, 400), "consent_kind.invalid");
}

#[laravel::test]
async fn tipi_separati_per_ente(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    ok(call(&ctx, &c, "POST", "/api/consent-kinds", Some(giornali())).await);
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let list = ok(send(
        &ctx.app,
        "GET",
        &ctx.b,
        "/api/consent-kinds",
        Some(&bruno),
        None,
    )
    .await);
    let codes: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|k| k["code"].as_str().unwrap())
        .collect();
    assert_eq!(
        codes,
        [
            "privacy",
            "images",
            "regulation",
            "marketing",
            "code_of_conduct"
        ]
    );
}

#[laravel::test]
async fn audit_dei_tipi(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    ok(call(&ctx, &c, "POST", "/api/consent-kinds", Some(giornali())).await);
    let tenant = ctx.tenant(&ctx.a).await;
    let created: i64 = tenancy::run(tenant, async || {
        sql::query(
            "select count(*) from audit_log where action = 'create' and entity = 'consent_kind'",
        )
        .scalar_one()
        .await
    })
    .await
    .unwrap();
    assert_eq!(created, 1);
}

async fn ente(ctx: &Ctx, c: &str) -> Value {
    ok(call(
        ctx,
        c,
        "POST",
        "/api/legal-entities",
        Some(json!({"code": "banda", "name": "Banda",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await)["id"]
        .clone()
}

fn informativa(entity: &Value, kind: &str, version: &str) -> Value {
    json!({"legal_entity_id": entity, "kind": kind, "version": version, "locale": "it",
        "title": "Giornali", "body": "Foto sui giornali.",
        "self_consent_age": 14, "guardian_signature_rule": "one"})
}

async fn archivia_giornali(ctx: &Ctx, c: &str) {
    ok(call(
        ctx,
        c,
        "PUT",
        "/api/consent-kinds/giornali",
        Some(json!({"name": "Foto sui giornali locali", "required": true, "archived": true})),
    )
    .await);
}

#[laravel::test]
async fn informative_dei_tipi(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let entity = ente(&ctx, &c).await;
    ok(call(&ctx, &c, "POST", "/api/consent-kinds", Some(giornali())).await);
    let post = |v: Value| call(&ctx, &c, "POST", "/api/notices", Some(v));
    let pubblicata = ok(post(informativa(&entity, "giornali", "1")).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        call(
            &ctx,
            &c,
            "POST",
            &format!("/api/notices/{pubblicata}/publication"),
            None
        )
        .await
        .status,
        204
    );
    let bozza = ok(post(informativa(&entity, "giornali", "2")).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let sconosciuto = post(informativa(&entity, "inesistente", "1")).await;
    assert_eq!(sconosciuto.body["error"]["code"], "notice.invalid");

    archivia_giornali(&ctx, &c).await;
    let nuova = post(informativa(&entity, "giornali", "3")).await;
    assert_eq!(nuova.body["error"]["code"], "notice.invalid");
    let modifica = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/notices/{bozza}"),
        Some(informativa(&entity, "giornali", "2")),
    )
    .await;
    assert_eq!(modifica.body["error"]["code"], "notice.invalid");
    let pubblica = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/notices/{bozza}/publication"),
        None,
    )
    .await;
    assert_eq!(pubblica.status, 400);
    assert_eq!(pubblica.body["error"]["code"], "notice.invalid");
    let list = ok(call(&ctx, &c, "GET", "/api/notices", None).await);
    let v1 = list
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["id"] == pubblicata.as_str())
        .unwrap();
    assert_eq!(v1["retired_at"], Value::Null);
    assert!(v1["published_at"].is_string());

    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let ente_b = ok(send(
        &ctx.app,
        "POST",
        &ctx.b,
        "/api/legal-entities",
        Some(&bruno),
        Some(json!({"code": "coro", "name": "Coro",
            "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await)["id"]
        .clone();
    let in_b = send(
        &ctx.app,
        "POST",
        &ctx.b,
        "/api/notices",
        Some(&bruno),
        Some(informativa(&ente_b, "giornali", "1")),
    )
    .await;
    assert_eq!(in_b.body["error"]["code"], "notice.invalid");
}

#[laravel::test]
async fn scheda_con_tipo_archiviato(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let entity = ente(&ctx, &c).await;
    ok(call(&ctx, &c, "POST", "/api/consent-kinds", Some(giornali())).await);
    let n = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/notices",
        Some(informativa(&entity, "giornali", "1")),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/notices/{n}/publication"),
        None,
    )
    .await);
    let mut ids = vec![];
    for nome in ["Eva", "Ugo"] {
        ids.push(
            ok(call(
                &ctx,
                &c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": nome, "last_name": "Blu"})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{}/consents", ids[0]),
        Some(json!({"notice_id": n, "granted": true, "given_by_person_id": null})),
    )
    .await);
    archivia_giornali(&ctx, &c).await;
    let scheda = |id: String| {
        let (ctx, c) = (&ctx, &c);
        async move { ok(call(ctx, c, "GET", &format!("/api/persons/{id}/consents"), None).await) }
    };
    let p1 = scheda(ids[0].clone()).await;
    let voce = p1
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["kind"] == "giornali")
        .unwrap();
    assert_eq!(voce["history"].as_array().unwrap().len(), 1);
    let p2 = scheda(ids[1].clone()).await;
    assert!(
        p2.as_array()
            .unwrap()
            .iter()
            .all(|k| k["kind"] != "giornali")
    );
}

/// Il portale di una famiglia: (cookie della mamma, figlio, offerta, ente dell'offerta).
async fn famiglia(ctx: &Ctx, c: &str) -> (String, String, Value, Value) {
    let (unit, kind) = structure(ctx, c).await;
    let offer = ok(call(
        ctx,
        c,
        "POST",
        "/api/offers",
        Some(json!({"code": "coro", "name": "Coro",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .clone();
    let mom = ok(call(
        ctx,
        c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Marta", "last_name": "Bassi",
        "birth_date": "1984-05-05", "email": "marta.bassi@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kid = person(ctx, c, "Teo", "2016-01-01").await;
    ok(call(ctx, c, "POST", "/api/guardianships", Some(json!({"guardian_id": mom, "ward_id": kid, "kind": "parent",
        "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    let marta = crate::portale::account_for(ctx, c, &mom, "marta.bassi@example.org").await;
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let entity = crate::common::section_entity(tenant, &unit).await;
    (marta, kid, offer, json!(entity))
}

/// Crea e pubblica un'informativa del tipo per l'ente; restituisce il suo id.
async fn pubblica(ctx: &Ctx, c: &str, entity: &Value, kind: &str) -> Value {
    let id = ok(call(
        ctx,
        c,
        "POST",
        "/api/notices",
        Some(informativa(entity, kind, "1")),
    )
    .await)["id"]
        .clone();
    ok(call(
        ctx,
        c,
        "POST",
        &format!("/api/notices/{}/publication", id.as_str().unwrap()),
        None,
    )
    .await);
    id
}

async fn iscrivi(
    ctx: &Ctx,
    marta: &str,
    kid: &str,
    offer: &Value,
    notices: &[&Value],
) -> crate::common::Resp {
    let consents: Vec<Value> = notices
        .iter()
        .map(|n| json!({"notice_id": n, "granted": true}))
        .collect();
    send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/portal/enroll",
        Some(marta),
        Some(json!({"person_id": kid, "offer_id": offer, "consents": consents})),
    )
    .await
}

async fn notices_of(ctx: &Ctx, marta: &str, offer: &Value) -> Vec<Value> {
    let path = format!("/api/portal/offers/{}/notices", offer.as_str().unwrap());
    send(&ctx.app, "GET", &ctx.a, &path, Some(marta), None)
        .await
        .body
        .as_array()
        .unwrap()
        .clone()
}

#[laravel::test]
async fn portale_con_tipi_dell_ente(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let (marta, kid, offer, entity) = famiglia(&ctx, &c).await;
    ok(call(&ctx, &c, "POST", "/api/consent-kinds", Some(giornali())).await);
    let privacy = pubblica(&ctx, &c, &entity, "privacy").await;
    let giornale = pubblica(&ctx, &c, &entity, "giornali").await;
    let list = notices_of(&ctx, &marta, &offer).await;
    let kinds: Vec<(&str, bool)> = list
        .iter()
        .map(|n| {
            (
                n["kind"].as_str().unwrap(),
                n["required"].as_bool().unwrap(),
            )
        })
        .collect();
    assert_eq!(kinds, [("giornali", true), ("privacy", true)]);
    let solo_privacy = iscrivi(&ctx, &marta, &kid, &offer, &[&privacy]).await;
    assert_eq!(
        solo_privacy.body["error"]["code"],
        "enrollment.choices_invalid"
    );
    let tutte = iscrivi(&ctx, &marta, &kid, &offer, &[&privacy, &giornale]).await;
    assert_eq!(tutte.status, 201, "{}", tutte.body);
}

#[laravel::test]
async fn obbligatorio_reso_facoltativo(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let (marta, kid, offer, entity) = famiglia(&ctx, &c).await;
    pubblica(&ctx, &c, &entity, "privacy").await;
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/consent-kinds/privacy",
        Some(json!({"required": false, "archived": false})),
    )
    .await);
    assert_eq!(notices_of(&ctx, &marta, &offer).await[0]["required"], false);
    let r = iscrivi(&ctx, &marta, &kid, &offer, &[]).await;
    assert_eq!(r.status, 201, "{}", r.body);
}

#[laravel::test]
async fn obbligatorio_senza_informativa(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let (marta, kid, offer, entity) = famiglia(&ctx, &c).await;
    ok(call(&ctx, &c, "POST", "/api/consent-kinds", Some(giornali())).await);
    let privacy = pubblica(&ctx, &c, &entity, "privacy").await;
    let r = iscrivi(&ctx, &marta, &kid, &offer, &[&privacy]).await;
    assert_eq!(r.status, 201, "{}", r.body);
}

#[laravel::test]
async fn archiviato_fuori_dal_portale(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = anna(&ctx).await;
    let (marta, kid, offer, entity) = famiglia(&ctx, &c).await;
    ok(call(&ctx, &c, "POST", "/api/consent-kinds", Some(giornali())).await);
    let privacy = pubblica(&ctx, &c, &entity, "privacy").await;
    pubblica(&ctx, &c, &entity, "giornali").await;
    archivia_giornali(&ctx, &c).await;
    let list = notices_of(&ctx, &marta, &offer).await;
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["kind"], "privacy");
    let r = iscrivi(&ctx, &marta, &kid, &offer, &[&privacy]).await;
    assert_eq!(r.status, 201, "{}", r.body);
}

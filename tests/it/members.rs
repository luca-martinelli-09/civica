//! Stato del socio con le regole della banda: anno solare, passaggio al 1° ottobre, tolleranza
//! di 5 mesi. Anteprima delle modifiche alle regole, stati manuali non sovrascritti, cessazione.

use crate::common::{Ctx, login, send, setup};
use app::error::AppError;
use app::membership::recompute;
use app::sql::Fetch as _;
use axum::http::StatusCode;
use chrono::{Duration, NaiveDate};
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

#[track_caller]
fn ok(r: crate::common::Resp) -> Value {
    assert!(r.status.is_success(), "{} {}", r.status, r.body);
    r.body
}

pub(crate) fn rules(new_months: i32) -> Value {
    json!([
        {"code": "new", "label": "Nuovo", "start_anchor": "admission", "end_anchor": "admission",
         "end_offset": {"months": new_months, "days": 0}, "counts_as_member": true, "portal_access": true, "sort": 1},
        {"code": "current", "label": "In regola", "start_anchor": "period_start", "end_anchor": "period_end",
         "counts_as_member": true, "can_vote": true, "portal_access": true, "card_valid": true, "sort": 2},
        {"code": "grace", "label": "Tolleranza", "start_anchor": "period_end", "end_anchor": "period_end",
         "end_offset": {"months": 5, "days": 0}, "counts_as_member": true, "can_vote": true, "sort": 3},
        {"code": "expired", "label": "Scaduto", "start_anchor": "period_end", "start_offset": {"months": 5, "days": 0}, "sort": 4},
        {"code": "honorary", "label": "Onorario", "is_manual": true, "counts_as_member": true, "can_vote": true,
         "renewal_reminders": false},
        {"code": "lapsed", "label": "Decaduto per morosità", "is_manual": true, "ends_membership": true, "end_reason_code": "lapse"}
    ])
}

#[laravel::test]
async fn regole_della_banda(app: laravel::Application) {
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
        Some(json!({"code": "banda", "name": "Banda APS",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let socio = ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "rollover_day": "10-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}, {"code": "allievo", "name": "Allievo"}], "admission_mode": "board_resolution"}))).await)["id"].as_str().unwrap().to_owned();
    let path = format!("/api/legal-entities/{entity}/membership-status-rules");
    ok(call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"rules": rules(3), "preview": false})),
    )
    .await);

    let person = |first: &'static str| {
        let c = c.clone();
        let ctx = &ctx;
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first, "last_name": "Sole"})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let (leo, ada) = (person("Leo").await, person("Ada").await);
    let today = app::tenancy::today_offline();
    let admit = |p: &str, on: NaiveDate| {
        json!({"legal_entity_id": entity, "party_id": p, "membership_type_id": socio,
        "category": "ordinario", "admitted_on": on, "admission_ref": "Delibera 3/2026"})
    };
    let leo_m = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/memberships",
        Some(admit(&leo, today - Duration::days(30))),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let ada_m = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/memberships",
        Some(admit(&ada, today - Duration::days(800))),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let again = call(
        &ctx,
        &c,
        "POST",
        "/api/memberships",
        Some(admit(&leo, today)),
    )
    .await;
    assert_eq!(again.body["error"]["code"], "membership.already_member");

    let book = ok(call(&ctx, &c, "GET", "/api/memberships", None).await);
    assert_eq!(
        (
            book[0]["member_number"].as_i64(),
            book[0]["status_code"].as_str()
        ),
        (Some(1), Some("new"))
    );
    assert!(
        book[1]["status_code"].is_null(),
        "senza quota né ammissione recente nessuna regola vale"
    );

    // la quota pagata il 15 ottobre copre fino alla fine dell'anno dopo
    let period = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/memberships/{ada_m}/periods"),
        Some(json!({"paid_on": "2026-10-15"})),
    )
    .await);
    assert_eq!(
        (period["starts_on"].as_str(), period["ends_on"].as_str()),
        (Some("2026-01-01"), Some("2027-12-31"))
    );

    // stato nel tempo, con lo stesso calcolo della notte (annullato alla fine)
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    let ada_id: Uuid = ada_m.parse().unwrap();
    let status_on = async |day: &str| {
        // calcolato e letto in una transazione che poi si annulla
        let mut code = None;
        let _ = app::tenancy::run(tenant, async || {
            recompute(Some(ada_id), day.parse().unwrap(), "prova").await?;
            code = app::sql::query("select status_code from membership where id = $1")
                .bind(ada_id)
                .scalar_one::<Option<String>>()
                .await?;
            Err::<(), AppError>(AppError::Internal("annullata".into()))
        })
        .await;
        code
    };
    for (day, expected) in [
        ("2027-06-01", "current"),
        ("2028-03-01", "grace"),
        ("2028-06-01", "expired"),
    ] {
        assert_eq!(status_on(day).await.as_deref(), Some(expected), "{day}");
    }

    // il rinnovo pagato in anticipo non toglie lo stato a chi è coperto dal periodo in corso
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/memberships/{ada_m}/periods"),
        Some(json!({"paid_on": "2028-03-15"})),
    )
    .await);
    for day in ["2027-06-01", "2028-06-01"] {
        assert_eq!(status_on(day).await.as_deref(), Some("current"), "{day}");
    }

    // anteprima: "Nuovo" senza durata toglie lo stato a Leo, ma non salva nulla
    let preview = ok(call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"rules": rules(0), "preview": true})),
    )
    .await);
    let changed: Vec<(&str, Option<&str>)> = preview
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["first_name"].as_str().unwrap(), c["to_code"].as_str()))
        .collect();
    assert_eq!(changed, [("Leo", None)]);
    let leo_now = ok(call(&ctx, &c, "GET", &format!("/api/memberships/{leo_m}"), None).await);
    assert_eq!(leo_now["member"]["status_code"], "new");
    // anteprima: "Nuovo" che vota fa acquistare il voto a Leo, anche se il suo stato resta
    let mut voting = rules(3);
    voting[0]["can_vote"] = json!(true);
    let preview = ok(call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"rules": voting, "preview": true})),
    )
    .await);
    assert_eq!(preview.as_array().unwrap().len(), 1, "{preview}");
    assert_eq!(
        (
            preview[0]["first_name"].as_str(),
            preview[0]["from_code"].as_str(),
            preview[0]["to_code"].as_str(),
            preview[0]["vote"].as_str()
        ),
        (Some("Leo"), Some("new"), Some("new"), Some("gains"))
    );

    // uno stato manuale resta anche dopo il calcolo; una decadenza chiude il rapporto
    let manual = |code: &str| json!({"code": code, "reason": "Delibera del consiglio", "ref": "Verbale 7/2026"});
    assert_eq!(
        call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/memberships/{leo_m}/status"),
            Some(manual("honorary"))
        )
        .await
        .status,
        StatusCode::NO_CONTENT
    );
    app::tenancy::run(tenant, async || {
        recompute(None, today, "calcolo automatico").await
    })
    .await
    .unwrap();
    let leo_now = ok(call(&ctx, &c, "GET", &format!("/api/memberships/{leo_m}"), None).await);
    assert_eq!(
        (
            leo_now["member"]["status_code"].as_str(),
            leo_now["member"]["status_is_manual"].as_bool()
        ),
        (Some("honorary"), Some(true))
    );
    assert_eq!(leo_now["history"][0]["ref"], "Verbale 7/2026");
    let unknown = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/memberships/{leo_m}/status"),
        Some(manual("current")),
    )
    .await;
    assert_eq!(
        unknown.body["error"]["code"], "membership.invalid",
        "solo stati manuali"
    );

    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/memberships/{ada_m}/status"),
        Some(manual("lapsed")),
    )
    .await);
    let book = ok(call(&ctx, &c, "GET", "/api/memberships", None).await);
    assert_eq!(
        book.as_array().unwrap().len(),
        1,
        "il rapporto cessato esce dal libro dei soci attivi"
    );
    let all = ok(call(&ctx, &c, "GET", "/api/memberships?include_ended=true", None).await);
    let ada_row = all
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["first_name"] == "Ada")
        .unwrap();
    assert_eq!(
        (ada_row["end_reason"].as_str(), ada_row["ended_on"].as_str()),
        (Some("lapse"), Some(today.to_string().as_str()))
    );
    let ada_only = ok(call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/memberships?include_ended=true&person_id={}",
            ada_row["person_id"].as_str().unwrap()
        ),
        None,
    )
    .await);
    assert_eq!(
        ada_only
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["first_name"].as_str())
            .collect::<Vec<_>>(),
        [Some("Ada")],
        "solo i rapporti della persona"
    );
}

#[laravel::test]
async fn domande_ratifica_e_decadenza(app: laravel::Application) {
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
        Some(json!({"code": "pro-loco", "name": "Pro Loco APS",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let new_type = |code: &str, mode: &str| {
        json!({"legal_entity_id": entity, "code": code, "name": code,
        "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": mode})
    };
    let socio = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-types",
        Some(new_type("socio", "board_resolution")),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let sostenitore = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-types",
        Some(new_type("sostenitore", "on_payment_with_ratification")),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/legal-entities/{entity}/membership-status-rules"),
        Some(json!({"rules": rules(3), "preview": false})),
    )
    .await);
    let person = |first: &'static str| {
        let c = c.clone();
        let ctx = &ctx;
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first, "last_name": "Rossi"})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let apply = |p: String, t: String| json!({"party_id": p, "membership_type_id": t, "category": "ordinario"});
    let today = app::tenancy::today_offline();

    // delibera del consiglio: senza riferimento non si approva
    let leo = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-applications",
        Some(apply(person("Leo").await, socio.clone())),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let decide = |r: Option<&str>| json!({"approve": true, "decided_on": today, "decision_ref": r});
    let no_ref = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{leo}/decision"),
        Some(decide(None)),
    )
    .await;
    assert_eq!(
        no_ref.body["error"]["code"],
        "membership.resolution_required"
    );
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{leo}/decision"),
        Some(decide(Some("Verbale 1/2026"))),
    )
    .await);
    let pending = ok(call(&ctx, &c, "GET", "/api/membership-applications", None).await);
    assert_eq!(pending, json!([]));

    // respinta: serve il motivo
    let ugo = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-applications",
        Some(apply(person("Ugo").await, socio.clone())),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let reject = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{ugo}/decision"),
        Some(json!({"approve": false, "decided_on": today})),
    )
    .await;
    assert_eq!(reject.body["error"]["code"], "membership.invalid");

    // registrata dopo: il giorno della presentazione, mai nel futuro
    let ivo = person("Ivo").await;
    let with_day = |d: &str| {
        let mut b = apply(ivo.clone(), socio.clone());
        b["submitted_on"] = json!(d);
        b
    };
    let future = call(
        &ctx,
        &c,
        "POST",
        "/api/membership-applications",
        Some(with_day("2099-01-01")),
    )
    .await;
    assert_eq!(future.body["error"]["code"], "membership.invalid");
    // online solo per una domanda arrivata online altrove e registrata dopo
    let mut live = apply(ivo.clone(), socio.clone());
    live["channel"] = json!("online");
    let res = call(&ctx, &c, "POST", "/api/membership-applications", Some(live)).await;
    assert_eq!(res.body["error"]["code"], "membership.invalid");
    let mut recorded = with_day("2025-10-03");
    recorded["channel"] = json!("online");
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-applications",
        Some(recorded),
    )
    .await);
    let pending = ok(call(&ctx, &c, "GET", "/api/membership-applications", None).await);
    let ivo_app = pending
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["first_name"] == "Ivo")
        .unwrap();
    assert_eq!(
        ivo_app["submitted_at"], "2025-10-02T22:00:00Z",
        "mezzanotte italiana"
    );
    assert_eq!(ivo_app["channel"], "online");
    let decided = call(
        &ctx,
        &c,
        "POST",
        &format!(
            "/api/membership-applications/{}/decision",
            ivo_app["id"].as_str().unwrap()
        ),
        Some(json!({"approve": false, "decided_on": today, "rejection_reason": "prova"})),
    )
    .await;
    assert!(decided.status.is_success(), "{}", decided.body);

    // al pagamento: socio subito, poi nell'elenco da ratificare
    let ada = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-applications",
        Some(apply(person("Ada").await, sostenitore)),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let member = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{ada}/payment"),
        Some(json!({"paid_on": today})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/memberships/{member}"), None).await);
    assert_eq!(
        detail["member"]["counts_as_member"], true,
        "il pagamento rende socio"
    );
    let to_ratify = ok(call(&ctx, &c, "GET", "/api/memberships/to-ratify", None).await);
    assert_eq!(to_ratify[0]["first_name"], "Ada");
    let wrong = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{leo}/payment"),
        Some(json!({"paid_on": today})),
    )
    .await;
    assert_eq!(wrong.status, StatusCode::NOT_FOUND, "domanda già decisa");
    let ratify = call(&ctx, &c, "POST", "/api/memberships/ratification",
        Some(json!({"membership_ids": [member], "ratified_on": today, "decision_ref": "Verbale 2/2026"}))).await;
    assert_eq!(ratify.status, StatusCode::NO_CONTENT);
    assert_eq!(
        ok(call(&ctx, &c, "GET", "/api/memberships/to-ratify", None).await),
        json!([])
    );

    // morosità: scaduta oltre la tolleranza, proposta al consiglio; decade solo con la delibera
    let eva = person("Eva").await;
    let eva_m = ok(call(&ctx, &c, "POST", "/api/memberships", Some(json!({"legal_entity_id": entity, "party_id": eva,
        "membership_type_id": socio, "category": "ordinario", "admitted_on": "2019-03-01", "admission_ref": "Verbale 1/2019"}))).await)["id"]
        .as_str().unwrap().to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/memberships/{eva_m}/periods"),
        Some(json!({"paid_on": "2020-02-01"})),
    )
    .await);
    let lapsing = ok(call(&ctx, &c, "GET", "/api/memberships/lapsing", None).await);
    let names: Vec<&str> = lapsing
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["first_name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Eva"], "chi è in regola o ammesso da poco non c'è");
    let lapse = |r: Option<&str>| json!({"code": "lapsed", "reason": "Morosità", "ref": r});
    let no_ref = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/memberships/{eva_m}/status"),
        Some(lapse(None)),
    )
    .await;
    assert_eq!(
        no_ref.body["error"]["code"],
        "membership.resolution_required"
    );
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/memberships/{eva_m}/status"),
        Some(lapse(Some("Verbale 3/2026"))),
    )
    .await);

    // decadenza in blocco dall'elenco degli scaduti: delibera obbligatoria, solo stati che chiudono
    let ugo = person("Ugo").await;
    let ugo_m = ok(call(&ctx, &c, "POST", "/api/memberships", Some(json!({"legal_entity_id": entity, "party_id": ugo,
        "membership_type_id": socio, "category": "ordinario", "admitted_on": "2019-03-01", "admission_ref": "Verbale 1/2019"}))).await)["id"]
        .as_str().unwrap().to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/memberships/{ugo_m}/periods"),
        Some(json!({"paid_on": "2020-02-01"})),
    )
    .await);
    let bulk = |code: &str, r: &str| {
        json!({"membership_ids": [ugo_m], "code": code, "reason": "Morosità",
        "decision_ref": r, "ended_on": "2026-06-30"})
    };
    let no_ref = call(
        &ctx,
        &c,
        "POST",
        "/api/memberships/lapse",
        Some(bulk("lapsed", " ")),
    )
    .await;
    assert_eq!(
        no_ref.body["error"]["code"],
        "membership.resolution_required"
    );
    let not_ending = call(
        &ctx,
        &c,
        "POST",
        "/api/memberships/lapse",
        Some(bulk("honorary", "Verbale 4/2026")),
    )
    .await;
    assert_eq!(
        not_ending.body["error"]["code"], "membership.invalid",
        "l'onorario non chiude il rapporto"
    );
    let done = call(
        &ctx,
        &c,
        "POST",
        "/api/memberships/lapse",
        Some(bulk("lapsed", "Verbale 4/2026")),
    )
    .await;
    assert_eq!(done.status, StatusCode::NO_CONTENT);
    assert_eq!(
        ok(call(&ctx, &c, "GET", "/api/memberships/lapsing", None).await),
        json!([]),
        "chi è decaduto esce dall'elenco"
    );
    let ugo_detail = ok(call(&ctx, &c, "GET", &format!("/api/memberships/{ugo_m}"), None).await);
    assert_eq!(ugo_detail["member"]["status_code"], "lapsed");
    assert_eq!(
        ugo_detail["member"]["ended_on"].as_str().map(|d| &d[..10]),
        Some("2026-06-30")
    );

    // libro soci: tutti, anche chi è cessato, per numero
    let book = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!("/api/memberships/book?legal_entity_id={entity}&format=xlsx"),
        Some(&c),
        None,
    )
    .await;
    assert_eq!(book.status, StatusCode::OK);
    let rows = app::tabular::read(&book.raw).unwrap();
    assert_eq!(rows.len(), 5, "intestazione e quattro soci");
    assert_eq!(rows[3][9], app::tabular::Cell::Text("lapse".into()));
}

/// La quota pagata come in CiviCRM: periodo, addebito «Quota associativa», incasso con la ricevuta;
/// la quota del tipo di tessera è quella proposta, importo 0 = solo il periodo.
#[laravel::test]
async fn quota_registrata_come_incasso(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let entity = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(json!({"code": "banda", "name": "Banda APS",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await));
    let socio = id(ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "rollover_day": "10-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": "board_resolution", "fee_cents": 500}))).await));
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/legal-entities/{entity}/membership-status-rules"),
        Some(json!({"rules": rules(3), "preview": false})),
    )
    .await);
    let types = ok(call(&ctx, &c, "GET", "/api/membership-types", None).await);
    assert_eq!(types[0]["fee_cents"], 500);
    let leo = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Sole"})),
    )
    .await));
    let mum = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Pia", "last_name": "Sole"})),
    )
    .await));
    let member = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/memberships",
        Some(json!({"legal_entity_id": entity, "party_id": leo,
        "membership_type_id": socio, "category": "ordinario", "admitted_on": "2025-01-10", "admission_ref": "Delibera 1/2025"})),
    )
    .await));
    let fee = |body: Value| {
        let (ctx, c, path) = (&ctx, c.clone(), format!("/api/memberships/{member}/fees"));
        async move { call(ctx, &c, "POST", &path, Some(body)).await }
    };

    // pagata dalla mamma in contanti a novembre: copre l'anno dopo, con la ricevuta
    let paid = ok(fee(json!({"paid_on": "2025-11-05", "amount_cents": 500, "method": "cash", "payer_person_id": mum})).await);
    assert_eq!(
        paid["period"]["ends_on"], "2026-12-31",
        "dal 1° ottobre copre anche l'anno dopo"
    );
    assert_eq!(paid["period"]["source"], "payment");
    assert!(paid["receipt"]["number"].is_string(), "{paid}");
    // nessun conto accoglie i contanti nell'ente di prova: l'avviso lo dice
    assert_eq!(paid["warnings"], json!(["cash_account.missing"]), "{paid}");
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{leo}/charges"),
        None,
    )
    .await);
    assert_eq!(charges[0]["description"], "Quota associativa 2026");
    assert_eq!(charges[0]["installments"][0]["paid_cents"], 500);
    let payments = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{mum}/payments"),
        None,
    )
    .await);
    assert_eq!(payments[0]["method"], "cash");

    // lo stesso anno di nuovo: il periodo ha già la sua quota, niente incasso scollegato
    let again = fee(json!({"paid_on": "2025-12-01", "amount_cents": 500, "method": "bank_transfer", "issue_receipt": false})).await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(again.body["error"]["code"], "membership.period_charged");
    // gratuita: solo il periodo, nessun addebito
    let free = ok(fee(json!({"paid_on": "2027-02-01", "amount_cents": 0, "method": "cash"})).await);
    assert_eq!(free["period"]["starts_on"], "2027-01-01");
    assert!(free["payment_id"].is_null());
    // pagata dopo con PayPal, fuori dal gestionale, su quel periodo già coperto: si collega a quello
    let late_paid = ok(fee(json!({"paid_on": "2027-03-01", "amount_cents": 500, "method": "paypal", "issue_receipt": false})).await);
    assert_eq!(late_paid["period"]["id"], free["period"]["id"]);
    assert!(late_paid["payment_id"].is_string());
    assert_eq!(
        ok(call(
            &ctx,
            &c,
            "GET",
            &format!("/api/persons/{leo}/charges"),
            None
        )
        .await)
        .as_array()
        .unwrap()
        .len(),
        2
    );
    let credit =
        fee(json!({"paid_on": "2026-11-01", "amount_cents": 500, "method": "credit"})).await;
    assert_eq!(credit.body["error"]["code"], "payment.invalid");
    // il rinnovo pagato dopo il 1° ottobre, con l'anno in corso già coperto: solo l'anno dopo,
    // senza sovrapporsi al periodo che c'è
    let renewal = ok(fee(json!({"paid_on": "2027-10-15", "amount_cents": 500, "method": "cash", "issue_receipt": false})).await);
    assert_eq!(renewal["period"]["starts_on"], "2028-01-01", "{renewal}");
    assert_eq!(renewal["period"]["ends_on"], "2028-12-31", "{renewal}");

    // cessata: lo storico fino alla cessazione sì, dopo no
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/memberships/{member}/status"),
        Some(json!({"code": "lapsed",
        "ended_on": "2026-06-30", "reason": "Decadenza per morosità", "ref": "Delibera 2/2026"})),
    )
    .await);
    let late = fee(json!({"paid_on": "2026-07-01", "amount_cents": 500, "method": "cash"})).await;
    assert_eq!(late.body["error"]["code"], "payment.invalid");
    assert_eq!(
        fee(json!({"paid_on": "2024-06-15", "amount_cents": 500, "method": "cash"}))
            .await
            .status,
        StatusCode::CREATED
    );
}

/// La tessera inclusa nell'iscrizione: la voce «Quota associativa» del listino, pagata per intero,
/// copre l'anno a chi è socio e fa entrare da ratificare chi non lo è; il corso da solo no.
#[laravel::test]
async fn tessera_inclusa_nell_iscrizione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let (unit, kind) = crate::offers::structure(&ctx, &c).await;
    let entity = ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let socio = id(ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "rollover_day": "10-01",
        "categories": [{"code": "musicista", "name": "Musicista"}, {"code": "allievo", "name": "Allievo"}], "admission_mode": "board_resolution"}))).await));
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/legal-entities/{entity}/membership-status-rules"),
        Some(json!({"rules": rules(3), "preview": false})),
    )
    .await);
    let offer = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "sarabanda", "name": "Sarabanda",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await));
    let prices = |quota: Value| {
        json!([
        {"code": "corso", "label": "Corso", "amount_cents": 27000, "revenue_nature": "specific_consideration"},
        {"code": "quota", "label": "Quota associativa", "amount_cents": 500, "revenue_nature": "membership_fee",
         "membership_type": quota, "membership_category": "allievo"}])
    };
    let wrong = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(prices(json!("tessera-x"))),
    )
    .await;
    assert_eq!(wrong.body["error"]["code"], "price.invalid");
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(prices(json!("socio"))),
    )
    .await);
    let listed = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/offers/{offer}/prices"),
        None,
    )
    .await);
    assert_eq!(listed[1]["membership_type"], "socio");

    let person = |first: &'static str| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first, "last_name": "Note"})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let (ada, leo) = (person("Ada").await, person("Leo").await);
    let leo_m = id(ok(call(&ctx, &c, "POST", "/api/memberships", Some(json!({"legal_entity_id": entity, "party_id": leo,
        "membership_type_id": socio, "category": "musicista", "admitted_on": "2024-01-10", "admission_ref": "Delibera 1/2024"}))).await));
    let installment = |p: String, label: &'static str| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            let charges =
                ok(call(ctx, &c, "GET", &format!("/api/persons/{p}/charges"), None).await);
            charges
                .as_array()
                .unwrap()
                .iter()
                .find(|ch| ch["description"] == label)
                .unwrap()["installments"][0]["id"]
                .clone()
        }
    };
    let pay = |p: String, inst: Value, cents: i64| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                "/api/payments",
                Some(json!({"payer_person_id": p, "method": "pos",
                "amount_cents": cents, "received_on": "2025-09-20", "installment_ids": [inst]})),
            )
            .await)
        }
    };
    for p in [&ada, &leo] {
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": p})),
        )
        .await);
    }

    // il corso pagato non tocca la tessera
    pay(ada.clone(), installment(ada.clone(), "Corso").await, 27000).await;
    let members = |q: &'static str| {
        let (ctx, c) = (&ctx, c.clone());
        async move { ok(call(ctx, &c, "GET", q, None).await) }
    };
    assert!(
        members("/api/memberships")
            .await
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["person_id"] != ada.as_str())
    );
    // metà quota nemmeno; pagata tutta, Ada entra come allieva da ratificare
    let quota = installment(ada.clone(), "Quota associativa").await;
    pay(ada.clone(), quota.clone(), 200).await;
    assert!(
        members("/api/memberships")
            .await
            .as_array()
            .unwrap()
            .iter()
            .all(|m| m["person_id"] != ada.as_str())
    );
    pay(ada.clone(), quota, 300).await;
    let to_ratify = members("/api/memberships/to-ratify").await;
    let new = to_ratify
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["person_id"] == ada.as_str())
        .expect("da ratificare")
        .clone();
    assert_eq!(new["category"], "allievo");
    assert_eq!(new["admitted_on"], "2025-09-20");
    let detail = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/memberships/{}", new["id"].as_str().unwrap()),
        None,
    )
    .await);
    assert_eq!(detail["periods"][0]["ends_on"], "2025-12-31");

    // Leo è già socio: l'anno coperto, nessuna tessera nuova
    pay(
        leo.clone(),
        installment(leo.clone(), "Quota associativa").await,
        500,
    )
    .await;
    let leo_detail = ok(call(&ctx, &c, "GET", &format!("/api/memberships/{leo_m}"), None).await);
    assert_eq!(leo_detail["periods"].as_array().unwrap().len(), 1);
    assert_eq!(leo_detail["periods"][0]["source"], "payment");
    assert_eq!(
        members("/api/memberships")
            .await
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["person_id"] == leo.as_str())
            .count(),
        1
    );

    // la quota compresa nel corso: il periodo senza addebito porta l'iscrizione e il nome dell'offerta;
    // cancellata l'iscrizione (qui una vecchia, ritirata), il periodo resta senza collegamento
    let (in_course, old) = app::tenancy::run(ctx.tenant(&ctx.a).await, async || -> laravel::Result<_> {
        let enrollment: Uuid = app::sql::query("select id from enrollment where person_id = $1")
            .bind(Uuid::parse_str(&leo).unwrap())
            .scalar_one()
            .await?;
        let old: Uuid = app::sql::query(
            "insert into enrollment (offer_id, person_id, status)
             select offer_id, person_id, 'withdrawn' from enrollment where id = $1 returning id",
        )
        .bind(enrollment)
        .scalar_one()
        .await?;
        let period = "insert into membership_period (membership_id, membership_type_id, starts_on, ends_on, enrollment_id)
             select id, membership_type_id, $2, $3, $4 from membership where id = $1";
        let leo_m = Uuid::parse_str(&leo_m).unwrap();
        let day = |d: &str| NaiveDate::parse_from_str(d, "%Y-%m-%d").unwrap();
        for (from, to, e) in [("2023-01-01", "2023-12-31", enrollment), ("2022-01-01", "2022-12-31", old)] {
            app::sql::query(period).bind(leo_m).bind(day(from)).bind(day(to)).bind(e).exec().await?;
        }
        app::sql::query("delete from enrollment where id = $1").bind(old).exec().await?;
        Ok((enrollment, old))
    })
    .await
    .unwrap();
    let leo_detail = ok(call(&ctx, &c, "GET", &format!("/api/memberships/{leo_m}"), None).await);
    let by_start = |d: &str| {
        leo_detail["periods"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["starts_on"] == d)
            .unwrap()
            .clone()
    };
    let p = by_start("2023-01-01");
    assert_eq!(p["enrollment_id"], in_course.to_string());
    assert_eq!(p["enrollment_offer_name"], "Sarabanda");
    assert!(p["charge_id"].is_null());
    let p = by_start("2022-01-01");
    assert!(
        p["enrollment_id"].is_null() && p["enrollment_offer_name"].is_null(),
        "{p} {old}"
    );
    assert!(by_start("2025-01-01")["enrollment_id"].is_null());
}

/// Il numero socio si cambia a mano (la numerazione delle tessere di prima), unico nell'entità; i
/// soci nuovi continuano dal più alto.
#[laravel::test]
async fn numero_socio_modificabile(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let entity = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(json!({"code": "banda", "name": "Banda APS",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await));
    let socio = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-types",
        Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": "board_resolution"})),
    )
    .await));
    let admit = |first: &'static str| {
        let (ctx, c, entity, socio) = (&ctx, c.clone(), entity.clone(), socio.clone());
        async move {
            let p = ok(call(
                ctx,
                &c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first, "last_name": "Tessera"})),
            )
            .await)["id"]
                .clone();
            ok(call(ctx, &c, "POST", "/api/memberships", Some(json!({"legal_entity_id": entity, "party_id": p,
                "membership_type_id": socio, "category": "ordinario", "admitted_on": "2025-01-10", "admission_ref": "Delibera 1/2025"}))).await)["id"]
                .as_str().unwrap().to_owned()
        }
    };
    let (ada, leo) = (admit("Ada").await, admit("Leo").await);
    let number = |m: String, n: i64| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            call(
                ctx,
                &c,
                "PUT",
                &format!("/api/memberships/{m}/number"),
                Some(json!({"member_number": n})),
            )
            .await
        }
    };
    assert_eq!(
        number(ada.clone(), 1234).await.status,
        StatusCode::NO_CONTENT
    );
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/memberships/{ada}"), None).await);
    assert_eq!(detail["member"]["member_number"], 1234);
    assert_eq!(detail["can_edit_number"], true);
    assert_eq!(
        number(leo.clone(), 1234).await.body["error"]["code"],
        "membership.number_taken"
    );
    assert_eq!(
        number(leo.clone(), 0).await.body["error"]["code"],
        "membership.invalid"
    );
    let bea = admit("Bea").await;
    let bea = ok(call(&ctx, &c, "GET", &format!("/api/memberships/{bea}"), None).await);
    assert_eq!(
        bea["member"]["member_number"], 1235,
        "il prossimo dopo il più alto"
    );

    // i campi personalizzati dei soci: gruppo, valore, scheda e interrogazione
    let group = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-field-groups",
        Some(json!({"code": "banda", "name": "Banda", "entity": "membership"})),
    )
    .await));
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-fields",
        Some(
            json!({"group_id": group, "key": "sezione", "label": "Sezione",
            "type": "text", "privacy_class": "common"}),
        ),
    )
    .await);
    let custom = format!("/api/memberships/{ada}/custom");
    let put = call(
        &ctx,
        &c,
        "PUT",
        &custom,
        Some(json!({"values": {"sezione": "ottoni"}})),
    )
    .await;
    assert_eq!(put.status, StatusCode::NO_CONTENT, "{:?}", put.body);
    let unknown = call(
        &ctx,
        &c,
        "PUT",
        &custom,
        Some(json!({"values": {"nessuno": 1}})),
    )
    .await;
    assert_eq!(unknown.body["error"]["code"], "auth.forbidden");
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/memberships/{ada}"), None).await);
    assert_eq!(detail["custom"], json!({"sezione": "ottoni"}));
    let text = "memberships?$select=number,custom/sezione&$filter=custom/sezione eq 'ottoni'";
    let encoded: String = text
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    let found = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/queries/preview?q={encoded}"),
        None,
    )
    .await);
    assert_eq!(found["rows"], json!([["1234", "ottoni"]]), "{found}");
    ok(call(
        &ctx,
        &c,
        "PUT",
        &custom,
        Some(json!({"values": {"sezione": null}})),
    )
    .await);
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/memberships/{ada}"), None).await);
    assert_eq!(detail["custom"], json!({}), "null toglie il valore");
}

/// Categorie di un tipo di tessera con codice e nome; minorenni e categoria a 18 anni si scelgono
/// fra quelle del tipo.
#[laravel::test]
async fn categorie_con_nome(app: laravel::Application) {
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
        Some(json!({"code": "banda", "name": "Banda APS",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let body = |minor: Value, adult: Value| {
        json!({"legal_entity_id": entity, "code": "socio", "name": "Socio", "period_kind": "fixed",
            "duration_months": 12, "fixed_start": "01-01", "admission_mode": "board_resolution",
            "categories": [{"code": "allievo", "name": "Allievo della scuola"}, {"code": "ordinario", "name": "Ordinario"}],
            "minor_categories": minor, "adult_category": adult})
    };
    let wrong = call(
        &ctx,
        &c,
        "POST",
        "/api/membership-types",
        Some(body(json!(["bambino"]), json!("ordinario"))),
    )
    .await;
    assert_eq!(
        wrong.body["error"]["code"], "membership.invalid",
        "minorenni fra le categorie del tipo"
    );
    let wrong = call(
        &ctx,
        &c,
        "POST",
        "/api/membership-types",
        Some(body(json!(["allievo"]), json!("adulto"))),
    )
    .await;
    assert_eq!(
        wrong.body["error"]["code"], "membership.invalid",
        "categoria a 18 anni fra quelle del tipo"
    );
    let mut twice = body(json!([]), Value::Null);
    twice["categories"] = json!([{"code": "a", "name": "A"}, {"code": "a", "name": "B"}]);
    let wrong = call(&ctx, &c, "POST", "/api/membership-types", Some(twice)).await;
    assert_eq!(
        wrong.body["error"]["code"], "membership.invalid",
        "codici diversi"
    );

    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-types",
        Some(body(json!(["allievo"]), json!("ordinario"))),
    )
    .await);
    let types = ok(call(&ctx, &c, "GET", "/api/membership-types", None).await);
    let t = types
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["legal_entity_id"] == entity.as_str())
        .unwrap();
    assert_eq!(
        t["categories"],
        json!([{"code": "allievo", "name": "Allievo della scuola"},
        {"code": "ordinario", "name": "Ordinario"}]),
        "nell'ordine scritto"
    );
    assert_eq!(t["minor_categories"], json!(["allievo"]));
    assert_eq!(t["adult_category"], "ordinario");
}

/// Quote e tessere si correggono e si eliminano: un periodo con un incasso valido no (prima si
/// annulla l'incasso), il suo addebito si annulla con lui; stato e copertura si ricalcolano. Fuori
/// dall'ente e senza permesso: 404 e 403; le eliminazioni finiscono nell'audit.
#[laravel::test]
async fn quote_e_tessere_correggibili(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let entity = id(ok(call(&ctx, &c, "POST", "/api/legal-entities", Some(json!({"code": "banda",
        "name": "Banda APS", "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1}))).await));
    let socio = id(ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "rollover_day": "10-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": "board_resolution", "fee_cents": 500}))).await));
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/legal-entities/{entity}/membership-status-rules"),
        Some(json!({"rules": rules(3), "preview": false})),
    )
    .await);
    let leo = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Sole"})),
    )
    .await));
    let admitted = ok(call(&ctx, &c, "POST", "/api/memberships", Some(json!({"legal_entity_id": entity,
        "party_id": leo, "membership_type_id": socio, "category": "ordinario", "admitted_on": "2025-01-10",
        "admission_ref": "Delibera 1/2025", "member_number": 41}))).await);
    // il numero delle tessere di prima, e lo stato, nella stessa risposta
    assert_eq!(admitted["member_number"], 41, "{admitted}");
    assert!(admitted.get("status_code").is_some(), "{admitted}");
    let member = id(admitted);
    let fees = format!("/api/memberships/{member}/fees");
    let paid = ok(call(
        &ctx,
        &c,
        "POST",
        &fees,
        Some(json!({"paid_on": "2025-11-05", "amount_cents": 500,
        "method": "cash", "issue_receipt": false})),
    )
    .await);
    let free = ok(call(
        &ctx,
        &c,
        "POST",
        &fees,
        Some(json!({"paid_on": "2027-02-01", "amount_cents": 0, "method": "cash"})),
    )
    .await);
    let (p1, p2) = (
        paid["period"]["id"].as_str().unwrap().to_owned(),
        free["period"]["id"].as_str().unwrap().to_owned(),
    );
    let detail_path = format!("/api/memberships/{member}");
    // con i periodi coperti non si elimina: si fa cessare
    let blocked = call(&ctx, &c, "DELETE", &detail_path, None).await;
    assert_eq!(blocked.status, StatusCode::CONFLICT);
    assert_eq!(blocked.body["error"]["code"], "membership.has_periods");
    // ammesso per errore, senza periodi: si elimina
    let ada = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ada", "last_name": "Errore"})),
    )
    .await));
    let wrong = id(ok(call(&ctx, &c, "POST", "/api/memberships", Some(json!({"legal_entity_id": entity,
        "party_id": ada, "membership_type_id": socio, "category": "ordinario", "admitted_on": "2025-01-10",
        "admission_ref": "Delibera 1/2025"}))).await));
    let gone = call(
        &ctx,
        &c,
        "DELETE",
        &format!("/api/memberships/{wrong}"),
        None,
    )
    .await;
    assert_eq!(gone.status, StatusCode::NO_CONTENT, "{}", gone.body);
    let after = call(&ctx, &c, "GET", &format!("/api/memberships/{wrong}"), None).await;
    assert_eq!(after.status, StatusCode::NOT_FOUND);
    let detail = || call(&ctx, &c, "GET", &detail_path, None);
    let d = ok(detail().await);
    let row = |d: &Value, p: &str| {
        d["periods"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == p)
            .cloned()
    };
    let r1 = row(&d, &p1).unwrap();
    assert_eq!(
        (&r1["amount_cents"], &r1["paid_cents"], &r1["method"]),
        (&json!(500), &json!(500), &json!("cash")),
        "{r1}"
    );
    assert!(r1["charge_id"].is_string() && r1["paid_on"] == "2025-11-05");
    assert!(row(&d, &p2).unwrap()["charge_id"].is_null());
    assert_eq!(r1["fee_status"], "paid");
    assert_eq!(
        row(&d, &p2).unwrap()["fee_status"],
        "due",
        "senza quota né esenzione"
    );

    // l'esenzione distingue chi non paga da una quota che manca
    let exemption = |p: &str| format!("/api/memberships/{member}/periods/{p}/exemption");
    let charged = call(
        &ctx,
        &c,
        "PUT",
        &exemption(&p1),
        Some(json!({"reason": "Onorario"})),
    )
    .await;
    assert_eq!(charged.status, StatusCode::CONFLICT, "ha già la sua quota");
    ok(call(
        &ctx,
        &c,
        "PUT",
        &exemption(&p2),
        Some(json!({"reason": "Socio onorario", "ref": "Delibera 4/2027"})),
    )
    .await);
    let r2 = row(&ok(detail().await), &p2).unwrap();
    assert_eq!(
        (&r2["fee_status"], &r2["exempt_ref"]),
        (&json!("exempt"), &json!("Delibera 4/2027")),
        "{r2}"
    );
    let again = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/memberships/{member}/fees"),
        Some(json!({"paid_on": "2027-03-01", "amount_cents": 500, "method": "cash"})),
    )
    .await;
    assert_eq!(
        again.status,
        StatusCode::CONFLICT,
        "un periodo esente ha già la sua quota"
    );
    let removed = call(&ctx, &c, "DELETE", &exemption(&p2), None).await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    assert_eq!(row(&ok(detail().await), &p2).unwrap()["fee_status"], "due");

    // le date si correggono, senza sovrapporsi; la copertura segue
    let period = |p: &str| format!("/api/memberships/{member}/periods/{p}");
    ok(call(
        &ctx,
        &c,
        "PUT",
        &period(&p2),
        Some(json!({"starts_on": "2027-01-01", "ends_on": "2027-06-30"})),
    )
    .await);
    assert_eq!(ok(detail().await)["member"]["covered_until"], "2027-06-30");
    let overlap = call(
        &ctx,
        &c,
        "PUT",
        &period(&p2),
        Some(json!({"starts_on": "2026-06-01", "ends_on": "2027-06-30"})),
    )
    .await;
    assert_eq!(overlap.body["error"]["code"], "membership.invalid");

    // da un altro ente non si vede; senza permesso si rifiuta
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let foreign = send(&ctx.app, "DELETE", &ctx.b, &period(&p2), Some(&bruno), None).await;
    assert_eq!(foreign.status, StatusCode::NOT_FOUND);
    let reader = limited(&ctx, &c, "lettrice", &["person.read"]).await;
    assert_eq!(
        call(&ctx, &reader, "DELETE", &period(&p2), None)
            .await
            .status,
        StatusCode::FORBIDDEN
    );

    // con l'incasso no
    let refused = call(&ctx, &c, "DELETE", &period(&p1), None).await;
    assert_eq!(refused.body["error"]["code"], "membership.fee_paid");
    let payment = r1["payment_id"].as_str().unwrap();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/payments/{payment}/void"),
        Some(json!({"reason": "registrata per errore"})),
    )
    .await);
    // l'anno dato da quell'incasso cade con lui, e la quota torna da pagare
    assert_eq!(
        call(&ctx, &c, "DELETE", &period(&p1), None).await.status,
        StatusCode::NOT_FOUND
    );
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{leo}/charges"),
        None,
    )
    .await);
    assert_eq!(
        charges[0]["installments"][0]["cancelled"], false,
        "{charges}"
    );
    ok(call(&ctx, &c, "DELETE", &period(&p2), None).await);
    let d = ok(detail().await);
    assert!(d["periods"].as_array().unwrap().is_empty() && d["member"]["covered_until"].is_null());
    let audited: i64 = app::tenancy::run(ctx.tenant(&ctx.a).await, async || {
        app::sql::query("select count(*) from audit_log where entity = 'membership_period' and action = 'delete'")
            .scalar_one()
            .await
    })
    .await
    .unwrap();
    assert_eq!(audited, 2);

    // tessere di affiliazione
    let body = ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/affiliation-bodies",
        Some(json!({"code": "anbima", "name": "ANBIMA", "kind": "national_network"})),
    )
    .await)["id"]
        .clone();
    for (from, to) in [("2026-01-01", "2026-12-31"), ("2027-01-01", "2027-12-31")] {
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/cards",
            Some(json!({"person_ids": [leo], "affiliation_body_id": body,
            "valid_from": from, "valid_to": to})),
        )
        .await);
    }
    let cards = ok(call(&ctx, &c, "GET", &format!("/api/persons/{leo}/cards"), None).await);
    let card = cards
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["valid_from"] == "2026-01-01")
        .map(|x| x["id"].as_str().unwrap().to_owned())
        .unwrap();
    let at = format!("/api/cards/{card}");
    ok(call(
        &ctx,
        &c,
        "PUT",
        &at,
        Some(json!({"card_number": " A-1 ", "card_type": "musicante",
        "valid_from": "2026-02-01", "valid_to": "2026-12-31", "insurance": ""})),
    )
    .await);
    let cards = ok(call(&ctx, &c, "GET", &format!("/api/persons/{leo}/cards"), None).await);
    let edited = cards
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == card.as_str())
        .unwrap();
    assert_eq!(
        (
            &edited["card_number"],
            &edited["valid_from"],
            &edited["insurance"]
        ),
        (&json!("A-1"), &json!("2026-02-01"), &Value::Null)
    );
    let overlap = call(
        &ctx,
        &c,
        "PUT",
        &at,
        Some(json!({"valid_from": "2026-02-01", "valid_to": "2027-03-31"})),
    )
    .await;
    assert_eq!(overlap.body["error"]["code"], "structure.dates_invalid");
    assert_eq!(
        send(&ctx.app, "DELETE", &ctx.b, &at, Some(&bruno), None)
            .await
            .status,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&ctx, &reader, "DELETE", &at, None).await.status,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(&ctx, &c, "DELETE", &at, None).await.status,
        StatusCode::NO_CONTENT
    );
    let left = ok(call(&ctx, &c, "GET", &format!("/api/persons/{leo}/cards"), None).await);
    assert_eq!(left.as_array().unwrap().len(), 1);
}

/// Un account dell'ente A con un ruolo dai soli permessi dati: il suo cookie di sessione.
pub(crate) async fn limited(ctx: &Ctx, c: &str, key: &str, permissions: &[&str]) -> String {
    let role = ok(call(
        ctx,
        c,
        "POST",
        "/api/roles",
        Some(json!({"key": key, "name": key, "permissions": permissions})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let email = format!("{key}@example.org");
    let person = ok(call(
        ctx,
        c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": key, "last_name": "Prova", "email": email})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let account = ok(call(
        ctx,
        c,
        "POST",
        "/api/accounts/invitations",
        Some(json!({"person_id": person})),
    )
    .await)["account_id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        ctx,
        c,
        "POST",
        "/api/role-assignments",
        Some(json!({"account_id": account, "role_id": role})),
    )
    .await);
    crate::common::activate(
        ctx.tenant(&ctx.a).await,
        Uuid::parse_str(&account).unwrap(),
        "password-limitata",
    )
    .await;
    login(&ctx.app, &ctx.a, &email, "password-limitata")
        .await
        .session_cookie
        .unwrap()
}

/// Soci enti (art. 35 c. 3 CTS): solo se l'entità li ammette e col rappresentante, nel libro con
/// la persona che lo rappresenta; la quota è un addebito dell'ente, pagato da lui, con la ricevuta.
#[laravel::test]
async fn soci_enti(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let entity_body = |admits: bool| {
        json!({"code": "banda", "name": "Banda APS", "legal_form": "aps", "tax_code": "01234567897",
               "fiscal_year_start_month": 1, "admits_entity_members": admits})
    };
    let entity = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(entity_body(false)),
    )
    .await));
    let socio = id(ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": "delegated", "fee_cents": 5000}))).await));
    let coro = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Coro Voci APS", "tax_code": "93012345678"})),
    )
    .await));
    let pia = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Pia", "last_name": "Coro"})),
    )
    .await));
    let admit = |representative: Option<&str>| {
        json!({"legal_entity_id": entity, "party_id": coro, "representative_person_id": representative,
               "membership_type_id": socio, "category": "ordinario", "admitted_on": "2026-02-01"})
    };
    let code = |r: crate::common::Resp| {
        r.body["error"]["code"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    };

    // l'entità non li ammette
    let refused = call(
        &ctx,
        &c,
        "POST",
        "/api/memberships",
        Some(admit(Some(&pia))),
    )
    .await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST);
    assert_eq!(code(refused), "membership.entities_not_admitted");
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/legal-entities/{entity}"),
        Some(entity_body(true)),
    )
    .await);
    let structure = ok(call(&ctx, &c, "GET", "/api/structure", None).await);
    assert!(
        structure
            .to_string()
            .contains("\"admits_entity_members\":true"),
        "{structure}"
    );
    // senza rappresentante
    let alone = call(&ctx, &c, "POST", "/api/memberships", Some(admit(None))).await;
    assert_eq!(code(alone), "membership.representative_required");
    let member = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/memberships",
        Some(admit(Some(&pia))),
    )
    .await));
    let again = call(
        &ctx,
        &c,
        "POST",
        "/api/memberships",
        Some(admit(Some(&pia))),
    )
    .await;
    assert_eq!(
        again.status,
        StatusCode::CONFLICT,
        "un solo rapporto aperto per soggetto"
    );
    // le regole di stato si cambiano anche con un ente fra i soci, che compare col suo nome
    let changed = ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/legal-entities/{entity}/membership-status-rules"),
        Some(json!({"preview": true, "rules": [{"code": "active", "label": "Attivo", "start_anchor": "admission",
            "counts_as_member": true}]})),
    )
    .await);
    assert!(changed.to_string().contains("Coro Voci APS"), "{changed}");

    // nel libro col nome dell'ente e il rappresentante; nella scheda della persona che lo rappresenta
    let book = ok(call(&ctx, &c, "GET", "/api/memberships", None).await);
    let row = book
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == member.as_str())
        .unwrap()
        .clone();
    assert_eq!(row["name"], "Coro Voci APS");
    assert_eq!(row["party_id"], coro.as_str());
    assert!(row["person_id"].is_null());
    assert_eq!(row["representative_name"], "Pia Coro");
    let mine = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/memberships?person_id={pia}"),
        None,
    )
    .await);
    assert_eq!(mine.as_array().unwrap().len(), 1);
    let file = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/memberships/book?legal_entity_id={entity}&format=csv"),
        None,
    )
    .await;
    assert!(file.status.is_success(), "{}", file.status);

    // la quota: addebito e incasso dell'ente, ricevuta intestata all'ente
    let paid = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/memberships/{member}/fees"),
        Some(json!({"paid_on": "2026-02-01", "amount_cents": 5000, "method": "bank_transfer"})),
    )
    .await);
    assert!(paid["receipt"]["number"].is_string(), "{paid}");
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/organizations/{coro}/charges"),
        None,
    )
    .await);
    assert_eq!(charges[0]["installments"][0]["paid_cents"], 5000);
    let payments = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/organizations/{coro}/payments"),
        None,
    )
    .await);
    assert_eq!(payments[0]["payer_name"], "Coro Voci APS");
    let manual = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/organizations/{coro}/charges"),
        Some(
            json!({"legal_entity_id": entity, "description": "Affitto sala", "amount_cents": 3000,
                    "revenue_nature": "specific_consideration"}),
        ),
    )
    .await);
    assert!(manual["id"].is_string());
    // l'ente paga da sé anche un addebito a mano, in contanti
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/organizations/{coro}/charges"),
        None,
    )
    .await);
    let rent = charges
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["description"] == "Affitto sala")
        .unwrap();
    let cash = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_organization_id": coro,
        "method": "cash", "amount_cents": 3000, "received_on": "2026-02-02",
        "installment_ids": [rent["installments"][0]["id"]]})),
    )
    .await);
    assert!(cash["receipt"]["number"].is_string(), "{cash}");
    let on_credit = call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_organization_id": coro,
        "method": "credit", "amount_cents": 100, "received_on": "2026-02-02",
        "installment_ids": [rent["installments"][0]["id"]]})),
    )
    .await;
    assert_eq!(on_credit.status, StatusCode::BAD_REQUEST);
    let tenant = ctx.tenant(&ctx.a).await;
    let recipient: String = app::tenancy::run(tenant, async || {
        app::sql::query(
            "select recipient ->> 'full_name' from fiscal_document where payment_id = $1::uuid",
        )
        .bind(paid["payment_id"].as_str().unwrap())
        .scalar_one()
        .await
    })
    .await
    .unwrap();
    assert_eq!(recipient, "Coro Voci APS");

    // una domanda di un ente, approvata, entra col rappresentante
    let lab = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Laboratorio Arte"})),
    )
    .await));
    let request = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-applications",
        Some(json!({"party_id": lab,
        "representative_person_id": pia, "membership_type_id": socio, "category": "ordinario"})),
    )
    .await));
    let pending = ok(call(&ctx, &c, "GET", "/api/membership-applications", None).await);
    assert_eq!(pending[0]["name"], "Laboratorio Arte");
    let decided = id(ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{request}/decision"),
        Some(json!({"approve": true, "decided_on": "2026-03-01"})),
    )
    .await));
    let detail = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/memberships/{decided}"),
        None,
    )
    .await);
    assert_eq!(detail["member"]["representative_name"], "Pia Coro");

    // esportazioni: l'ente fra i soci attivi, col rappresentante; l'anagrafica unica con i due tipi
    let listed = ok(call(&ctx, &c, "GET",
        "/api/lists/members/preview?columns=Tipo%7CCognome%7CCodice%20fiscale%7CRappresentante&q=Coro", None).await);
    assert_eq!(
        listed["rows"][0],
        json!(["Ente", "Coro Voci APS", "93012345678", "Pia Coro"])
    );
    let parties = ok(call(
        &ctx,
        &c,
        "GET",
        "/api/lists/parties/preview?columns=Tipo%7CNome%7CSocio&sort=Nome&q=Coro",
        None,
    )
    .await);
    assert_eq!(
        parties["rows"],
        json!([
            ["Persona", "Coro Pia", "no"],
            ["Organizzazione", "Coro Voci APS", "sì"]
        ])
    );

    // da un altro ente non si vede
    let other = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let hidden = send(
        &ctx.app,
        "GET",
        &ctx.b,
        &format!("/api/memberships/{member}"),
        Some(&other),
        None,
    )
    .await;
    assert_eq!(hidden.status, StatusCode::NOT_FOUND);
    let hidden = send(
        &ctx.app,
        "GET",
        &ctx.b,
        &format!("/api/organizations/{coro}/charges"),
        Some(&other),
        None,
    )
    .await;
    assert_eq!(hidden.status, StatusCode::NOT_FOUND);

    // senza permessi sui pagamenti non si addebita
    let limited = limited(&ctx, &c, "lettore", &["person.read"]).await;
    let denied = call(
        &ctx,
        &limited,
        "POST",
        &format!("/api/organizations/{coro}/charges"),
        Some(
            json!({"legal_entity_id": entity, "description": "x", "amount_cents": 100,
                    "revenue_nature": "specific_consideration"}),
        ),
    )
    .await;
    assert_eq!(denied.status, StatusCode::FORBIDDEN);

    // il registro tiene l'ammissione dell'ente
    let audited: i64 = app::tenancy::run(tenant, async || {
        app::sql::query(
            "select count(*) from audit_log where entity = 'membership' and action = 'create'
                         and after ->> 'organization_id' = $1",
        )
        .bind(&coro)
        .scalar_one()
        .await
    })
    .await
    .unwrap();
    assert_eq!(audited, 1);

    // e lo mostra nella scheda dell'ente, coi nomi al posto degli id
    let activity = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/parties/{coro}/activity?category=membership"),
        None,
    )
    .await);
    let created = activity["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["entity"] == "membership" && e["action"] == "create")
        .expect("ammissione nel registro dell'ente");
    let after = |f: &str| {
        created["changes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["field"] == f)
            .map(|c| c["after"].clone())
    };
    assert_eq!(after("membership_type_id"), Some(json!("Socio")));
    assert_eq!(after("representative_person_id"), Some(json!("Coro Pia")));
}

#[laravel::test]
async fn addebito_della_quota_di_un_periodo(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let entity = id(ok(call(&ctx, &c, "POST", "/api/legal-entities", Some(json!({"code": "banda",
        "name": "Banda APS", "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1}))).await));
    let socio = id(ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "rollover_day": "10-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": "board_resolution", "fee_cents": 500}))).await));
    let person = |first: &'static str| {
        let c = c.clone();
        let ctx = &ctx;
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first, "last_name": "Sole"})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let (leo, bea) = (person("Leo").await, person("Bea").await);
    let member = id(ok(call(&ctx, &c, "POST", "/api/memberships", Some(json!({"legal_entity_id": entity,
        "party_id": leo, "membership_type_id": socio, "category": "ordinario", "admitted_on": "2025-01-10", "admission_ref": "Delibera 1/2025"}))).await));
    // tre anni senza importo
    let mut periods = vec![];
    for on in ["2025-03-01", "2026-03-01", "2027-03-01"] {
        let r = ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/memberships/{member}/fees"),
            Some(json!({"paid_on": on, "amount_cents": 0, "method": "cash"})),
        )
        .await);
        periods.push(r["period"]["id"].as_str().unwrap().to_owned());
    }
    let charge = |who: &str, description: &str, nature: &str| {
        let (c, who, body) = (
            c.clone(),
            who.to_owned(),
            json!({"legal_entity_id": entity, "description": description, "amount_cents": 500,
                   "revenue_nature": nature, "due_on": "2025-02-01"}),
        );
        let ctx = &ctx;
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                &format!("/api/persons/{who}/charges"),
                Some(body),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let other = charge(&leo, "Spartiti", "specific_consideration").await;
    let fee = charge(&leo, "Quota associativa 2025", "membership_fee").await;
    let cancelled = charge(&leo, "Quota associativa 2025 doppia", "membership_fee").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/charges/{cancelled}/cancellation"),
        Some(json!({"reason": "doppia"})),
    )
    .await);
    let foreign = charge(&bea, "Quota associativa 2025", "membership_fee").await;

    let path = |p: &str, tail: &str| format!("/api/memberships/{member}/periods/{p}/{tail}");
    let p1 = &periods[0];
    let list = ok(call(&ctx, &c, "GET", &path(p1, "charge-candidates"), None).await);
    let ids: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, [fee.as_str(), other.as_str()], "{list}");
    assert_eq!(
        (
            &list[0]["is_fee"],
            &list[0]["same_year"],
            &list[0]["amount_cents"]
        ),
        (&json!(true), &json!(true), &json!(500))
    );

    // di un'altra persona o annullato: no; il suo sì
    for bad in [&foreign, &cancelled] {
        let r = call(
            &ctx,
            &c,
            "PUT",
            &path(p1, "charge"),
            Some(json!({"charge_id": bad})),
        )
        .await;
        assert_eq!(
            r.body["error"]["code"], "membership.charge_unavailable",
            "{}",
            r.body
        );
    }
    ok(call(
        &ctx,
        &c,
        "PUT",
        &path(p1, "charge"),
        Some(json!({"charge_id": fee})),
    )
    .await);
    let detail_path = format!("/api/memberships/{member}");
    let row = |d: &Value, p: &str| {
        d["periods"]
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["id"] == p)
            .cloned()
            .unwrap()
    };
    let d = ok(call(&ctx, &c, "GET", &detail_path, None).await);
    assert_eq!(
        (&row(&d, p1)["charge_id"], &row(&d, p1)["amount_cents"]),
        (&json!(fee), &json!(500))
    );
    // già collegato a un altro periodo
    let taken = call(
        &ctx,
        &c,
        "PUT",
        &path(&periods[1], "charge"),
        Some(json!({"charge_id": fee})),
    )
    .await;
    assert_eq!(taken.body["error"]["code"], "membership.charge_unavailable");

    // da un altro ente non si vede; senza permesso si rifiuta
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let r = send(
        &ctx.app,
        "DELETE",
        &ctx.b,
        &path(p1, "charge"),
        Some(&bruno),
        None,
    )
    .await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let reader = limited(&ctx, &c, "lettore-quote", &["person.read"]).await;
    for (method, tail) in [("DELETE", "charge"), ("GET", "charge-candidates")] {
        assert_eq!(
            call(&ctx, &reader, method, &path(p1, tail), None)
                .await
                .status,
            StatusCode::FORBIDDEN
        );
    }

    // scollegato, l'addebito resta e torna fra i collegabili
    assert_eq!(
        call(&ctx, &c, "DELETE", &path(p1, "charge"), None)
            .await
            .status,
        StatusCode::NO_CONTENT
    );
    let d = ok(call(&ctx, &c, "GET", &detail_path, None).await);
    assert!(row(&d, p1)["charge_id"].is_null());
    let list = ok(call(&ctx, &c, "GET", &path(p1, "charge-candidates"), None).await);
    assert_eq!(list[0]["id"], json!(fee));

    // registrata da pagare: l'anno è quello del periodo
    let p2 = &periods[1];
    ok(call(
        &ctx,
        &c,
        "POST",
        &path(p2, "charge"),
        Some(json!({"amount_cents": 500})),
    )
    .await);
    let d = ok(call(&ctx, &c, "GET", &detail_path, None).await);
    let r2 = row(&d, p2);
    assert_eq!(
        (&r2["amount_cents"], &r2["paid_cents"]),
        (&json!(500), &json!(0)),
        "{r2}"
    );
    let again = call(
        &ctx,
        &c,
        "POST",
        &path(p2, "charge"),
        Some(json!({"amount_cents": 500})),
    )
    .await;
    assert_eq!(again.body["error"]["code"], "membership.invalid");
    // registrata e pagata subito
    let p3 = &periods[2];
    let bad = call(
        &ctx,
        &c,
        "POST",
        &path(p3, "charge"),
        Some(json!({"amount_cents": 500, "paid_on": "2027-02-01", "method": "credit"})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "payment.invalid");
    let saved = ok(call(&ctx, &c, "POST", &path(p3, "charge"),
        Some(json!({"amount_cents": 500, "paid_on": "2027-02-01", "method": "cash", "issue_receipt": false}))).await);
    assert!(saved["payment_id"].is_string());
    let d = ok(call(&ctx, &c, "GET", &detail_path, None).await);
    let r3 = row(&d, p3);
    assert_eq!(
        (&r3["paid_cents"], &r3["paid_on"], &r3["method"]),
        (&json!(500), &json!("2027-02-01"), &json!("cash")),
        "{r3}"
    );
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{leo}/charges"),
        None,
    )
    .await);
    let descriptions: Vec<&str> = charges
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["description"].as_str().unwrap())
        .collect();
    assert!(
        descriptions.contains(&"Quota associativa 2026")
            && descriptions.contains(&"Quota associativa 2027"),
        "{descriptions:?}"
    );
}

/// Modifiche in massa: anteprima sugli id, esecuzione che salta chi è cambiato nel frattempo,
/// annullo che non tocca chi è cambiato dopo.
#[laravel::test]
async fn modifiche_in_massa(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let entity = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(json!({"code": "banda", "name": "Banda APS",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await));
    let socio = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-types",
        Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}, {"code": "fondatore", "name": "Fondatore"}],
        "admission_mode": "board_resolution"})),
    )
    .await));
    let (mut ids, mut people) = (vec![], vec![]);
    for first in ["Ada", "Bea", "Cesare", "Dino"] {
        let p = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/persons",
            Some(json!({"first_name": first, "last_name": "Massa"})),
        )
        .await)["id"]
            .clone();
        people.push(p.clone());
        ids.push(id(ok(call(&ctx, &c, "POST", "/api/memberships", Some(json!({"legal_entity_id": entity, "party_id": p,
            "membership_type_id": socio, "category": "ordinario", "admitted_on": "2025-01-10", "admission_ref": "Delibera 1/2025"}))).await)));
    }
    let category = |m: String, value: &'static str| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            call(
                ctx,
                &c,
                "PUT",
                &format!("/api/memberships/{m}/category"),
                Some(json!({"category": value})),
            )
            .await
        }
    };
    let read = |m: String| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            ok(call(ctx, &c, "GET", &format!("/api/memberships/{m}"), None).await)["member"]
                ["category"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    category(ids[3].clone(), "fondatore").await;

    // le protezioni: un solo bersaglio, mai vuoto
    let bad = call(
        &ctx,
        &c,
        "POST",
        "/api/bulk-changes",
        Some(json!({"entity": "memberships", "action": "set_category", "values": {"category": "fondatore"}})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "bulk.target_invalid");
    let unknown = call(
        &ctx,
        &c,
        "POST",
        "/api/bulk-changes",
        Some(json!({"entity": "memberships", "action": "delete", "all": true, "values": {}})),
    )
    .await;
    assert_eq!(unknown.body["error"]["code"], "bulk.action_unknown");

    // anteprima per filtro: i tre ordinari cambiano, il fondatore non c'è
    let preview = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bulk-changes",
        Some(json!({"entity": "memberships", "action": "set_category",
            "filter": "category eq 'ordinario' and holderLastName eq 'Massa'", "values": {"category": "fondatore"}})),
    )
    .await);
    assert_eq!(
        (preview["changed"].as_i64(), preview["skipped"].as_i64()),
        (Some(3), Some(0)),
        "{preview}"
    );
    // anteprima per id: il fondatore si salta perché ha già quel valore
    let preview = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bulk-changes",
        Some(json!({"entity": "memberships", "action": "set_category", "ids": ids, "values": {"category": "fondatore"}})),
    )
    .await);
    assert_eq!(
        (preview["changed"].as_i64(), preview["skipped"].as_i64()),
        (Some(3), Some(1)),
        "{preview}"
    );
    assert_eq!(preview["status"], "preview");
    let change = id(preview.clone());
    let item = |v: &Value, m: &str| {
        v["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["id"] == m)
            .unwrap()
            .clone()
    };
    assert_eq!(item(&preview, &ids[3])["reason"], "bulk.unchanged");
    assert_eq!(item(&preview, &ids[0])["before"], "ordinario");
    // Bea cambia fra anteprima ed esecuzione: resta com'è e compare fra i saltati
    category(ids[1].clone(), "sostenitore").await;
    let run = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/bulk-changes/{change}/run"),
        None,
    )
    .await);
    assert_eq!(run["status"], "applied");
    assert_eq!(item(&run, &ids[1])["reason"], "bulk.changed", "{run}");
    assert_eq!(
        (
            read(ids[0].clone()).await,
            read(ids[1].clone()).await,
            read(ids[2].clone()).await
        ),
        ("fondatore".into(), "sostenitore".into(), "fondatore".into())
    );
    let twice = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/bulk-changes/{change}/run"),
        None,
    )
    .await;
    assert_eq!(twice.body["error"]["code"], "bulk.not_preview");

    // annullo: Cesare è cambiato dopo e non si tocca
    category(ids[2].clone(), "onorario").await;
    let undo = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/bulk-changes/{change}/reversal"),
        None,
    )
    .await);
    assert_eq!(undo["status"], "undone");
    assert_eq!(item(&undo, &ids[0])["outcome"], "undone");
    assert_eq!(item(&undo, &ids[2])["reason"], "bulk.changed", "{undo}");
    assert_eq!(read(ids[0].clone()).await, "ordinario");
    assert_eq!(read(ids[2].clone()).await, "onorario");
    let history = ok(call(&ctx, &c, "GET", "/api/bulk-changes", None).await);
    assert!(
        history
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h["id"] == change.as_str())
    );

    // i campi aggiuntivi delle persone
    let group = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-field-groups",
        Some(json!({"code": "canale", "name": "Canale"})),
    )
    .await));
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-fields",
        Some(
            json!({"group_id": group, "key": "canale", "label": "Canale della domanda",
            "type": "text", "privacy_class": "common"}),
        ),
    )
    .await);
    let preview = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bulk-changes",
        Some(json!({"entity": "persons", "action": "set_custom", "ids": people, "values": {"canale": "cartaceo"}})),
    )
    .await);
    assert_eq!(preview["changed"], 4, "{preview}");
    let run = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/bulk-changes/{}/run", preview["id"].as_str().unwrap()),
        None,
    )
    .await);
    assert_eq!(run["changed"], 4, "{run}");
    let values = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{}/custom", people[0].as_str().unwrap()),
        None,
    )
    .await);
    assert!(values.to_string().contains("cartaceo"), "{values}");
}

#[laravel::test]
async fn archivio_tag_e_stato_in_massa(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let id = |v: Value| v["id"].as_str().unwrap().to_owned();
    let group = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-field-groups",
        Some(json!({"code": "canale", "name": "Canale"})),
    )
    .await));
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-fields",
        Some(
            json!({"group_id": group, "key": "canale", "label": "Canale della domanda",
            "type": "text", "privacy_class": "common"}),
        ),
    )
    .await);
    // i campi aggiuntivi insieme alla scheda; un campo che non c'è annulla tutta la richiesta
    let mut people = vec![];
    for first in ["Ada", "Bea", "Cesare"] {
        people.push(id(ok(call(
            &ctx,
            &c,
            "POST",
            "/api/persons",
            Some(json!({"first_name": first, "last_name": "Tag", "custom": {"canale": "web"}})),
        )
        .await)));
    }
    let custom = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{}/custom", people[0]),
        None,
    )
    .await);
    assert_eq!(custom["values"]["canale"], "web", "{custom}");
    let wrong = call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Zeno", "last_name": "Tag", "custom": {"manca": 1}})),
    )
    .await;
    assert_eq!(wrong.status, StatusCode::FORBIDDEN, "{}", wrong.body);
    let listed = |path: String| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            let page = ok(call(ctx, &c, "GET", &path, None).await);
            let mut names: Vec<String> = page["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|p| p["last_name"] == "Tag")
                .map(|p| p["first_name"].as_str().unwrap().to_owned())
                .collect();
            names.sort();
            names
        }
    };
    assert_eq!(
        listed("/api/persons?q=Tag".into()).await,
        ["Ada", "Bea", "Cesare"]
    );

    // tag di una persona: puliti e senza doppioni
    let tags = ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/persons/{}/tags", people[0]),
        Some(json!({"tags": ["  coro ", "Coro", "volontari"]})),
    )
    .await);
    assert_eq!(tags, json!(["coro", "volontari"]));
    let bad = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/persons/{}/tags", people[0]),
        Some(json!({"tags": [" "]})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "person.tag_invalid");

    // in massa: il tag a tutti e tre, chi ce l'ha già si salta
    let bulk = |body: Value| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            let preview = ok(call(ctx, &c, "POST", "/api/bulk-changes", Some(body)).await);
            let run = ok(call(
                ctx,
                &c,
                "POST",
                &format!("/api/bulk-changes/{}/run", preview["id"].as_str().unwrap()),
                None,
            )
            .await);
            (preview, run)
        }
    };
    let (preview, run) = bulk(
        json!({"entity": "persons", "action": "add_tag", "ids": people,
        "values": {"tag": "CORO"}}),
    )
    .await;
    assert_eq!(
        (preview["changed"].as_u64(), preview["skipped"].as_u64()),
        (Some(2), Some(1)),
        "{preview}"
    );
    assert_eq!(run["changed"], 2, "{run}");
    assert_eq!(
        listed("/api/persons?tag=coro".into()).await,
        ["Ada", "Bea", "Cesare"]
    );
    let used = ok(call(&ctx, &c, "GET", "/api/person-tags", None).await);
    assert!(
        used.as_array().unwrap().iter().any(|t| t["tag"]
            .as_str()
            .is_some_and(|t| t.eq_ignore_ascii_case("coro"))
            && t["people"] == 3),
        "{used}"
    );
    let q = "persons?$select=firstName,tags&$filter=contains(tags,'CORO')";
    let encoded: String = q
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    let found = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/queries/preview?q={encoded}"),
        None,
    )
    .await);
    assert!(found["rows"].to_string().contains("Bea"), "{found}");
    let (_, run) = bulk(
        json!({"entity": "persons", "action": "remove_tag", "ids": [people[1], people[2]],
        "values": {"tag": "coro"}}),
    )
    .await;
    assert_eq!(run["changed"], 2, "{run}");
    assert_eq!(listed("/api/persons?tag=coro".into()).await, ["Ada"]);
    assert_eq!(
        listed("/api/persons?q=Tag&empty=tag".into()).await,
        ["Bea", "Cesare"]
    );

    // archivio: una persona, poi in massa, e l'annullo la rimette nell'anagrafica
    assert_eq!(
        call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/persons/{}/archive", people[0]),
            None
        )
        .await
        .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(listed("/api/persons?q=Tag".into()).await, ["Bea", "Cesare"]);
    assert_eq!(
        listed("/api/persons?q=Tag&archived=true".into()).await,
        ["Ada"]
    );
    let card = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{}", people[0]),
        None,
    )
    .await);
    assert!(card["archived_at"].is_string(), "{card}");
    assert_eq!(card["tags"], json!(["coro", "volontari"]));
    let (preview, run) = bulk(
        json!({"entity": "persons", "action": "set_archived", "ids": people,
        "values": {"archived": true}}),
    )
    .await;
    assert_eq!(preview["skipped"], 1, "{preview}");
    assert!(listed("/api/persons?q=Tag".into()).await.is_empty());
    let undone = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/bulk-changes/{}/reversal", run["id"].as_str().unwrap()),
        None,
    )
    .await);
    assert_eq!(undone["status"], "undone", "{undone}");
    assert_eq!(listed("/api/persons?q=Tag".into()).await, ["Bea", "Cesare"]);
    assert_eq!(
        call(
            &ctx,
            &c,
            "DELETE",
            &format!("/api/persons/{}/archive", people[0]),
            None
        )
        .await
        .status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        listed("/api/persons?q=Tag".into()).await,
        ["Ada", "Bea", "Cesare"]
    );

    // stato manuale in massa: solo uno stato manuale che non chiude il rapporto
    let entity = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(json!({"code": "banda", "name": "Banda APS",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await));
    let socio = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-types",
        Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01",
        "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": "board_resolution"})),
    )
    .await));
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/legal-entities/{entity}/membership-status-rules"),
        Some(json!({"rules": rules(3), "preview": false})),
    )
    .await);
    let mut members = vec![];
    for p in &people {
        members.push(id(ok(call(&ctx, &c, "POST", "/api/memberships", Some(json!({"legal_entity_id": entity, "party_id": p,
            "membership_type_id": socio, "category": "ordinario", "admitted_on": "2025-01-10", "admission_ref": "Delibera 1/2025"}))).await)));
    }
    let status = |m: &String| {
        let (ctx, c, m) = (&ctx, c.clone(), m.clone());
        async move {
            let member = ok(call(ctx, &c, "GET", &format!("/api/memberships/{m}"), None).await);
            (
                member["member"]["status_code"].as_str().map(str::to_owned),
                member["member"]["status_is_manual"].as_bool(),
            )
        }
    };
    let before = status(&members[0]).await;
    let ends = call(
        &ctx,
        &c,
        "POST",
        "/api/bulk-changes",
        Some(
            json!({"entity": "memberships", "action": "set_status", "ids": members,
            "values": {"code": "lapsed", "reason": "prova"}}),
        ),
    )
    .await;
    assert_eq!(
        ok(ends)["skipped"],
        3,
        "lo stato che chiude il rapporto non si dà in massa"
    );
    let (preview, run) = bulk(
        json!({"entity": "memberships", "action": "set_status", "ids": members,
        "values": {"code": "honorary", "reason": "Assemblea", "ref": "Verbale 3/2026"}}),
    )
    .await;
    assert_eq!(preview["changed"], 3, "{preview}");
    assert_eq!(run["changed"], 3, "{run}");
    assert_eq!(
        status(&members[0]).await,
        (Some("honorary".into()), Some(true))
    );
    let history = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/memberships/{}", members[0]),
        None,
    )
    .await);
    assert!(history.to_string().contains("Verbale 3/2026"), "{history}");
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/bulk-changes/{}/reversal", run["id"].as_str().unwrap()),
        None,
    )
    .await);
    assert_eq!(status(&members[0]).await, before);
}

#[laravel::test]
async fn domande_approvate_in_blocco(app: laravel::Application) {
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
        Some(json!({"code": "pro-loco", "name": "Pro Loco APS",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let new_type = |code: &str, mode: &str| {
        json!({"legal_entity_id": entity, "code": code, "name": code,
        "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01", "categories": [{"code": "ordinario", "name": "Ordinario"}], "admission_mode": mode})
    };
    let mut types = vec![];
    for (code, mode) in [
        ("socio", "board_resolution"),
        ("sostenitore", "on_payment_with_ratification"),
    ] {
        let t = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/membership-types",
            Some(new_type(code, mode)),
        )
        .await);
        types.push(t["id"].as_str().unwrap().to_owned());
    }
    let mut apps = vec![];
    for (first, t) in [("Leo", &types[0]), ("Ada", &types[0]), ("Ugo", &types[1])] {
        let p = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/persons",
            Some(json!({"first_name": first, "last_name": "Rossi"})),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let a = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/membership-applications",
            Some(json!({"party_id": p, "membership_type_id": t, "category": "ordinario"})),
        )
        .await);
        apps.push(a["id"].as_str().unwrap().to_owned());
    }
    let today = app::tenancy::today_offline();
    let bulk =
        |r: Option<&str>| json!({"application_ids": apps, "decided_on": today, "decision_ref": r});

    // con una domanda a delibera, senza delibera non passa nulla
    let no_ref = call(
        &ctx,
        &c,
        "POST",
        "/api/membership-applications/decisions",
        Some(bulk(None)),
    )
    .await;
    assert_eq!(
        no_ref.body["error"]["code"],
        "membership.resolution_required"
    );
    assert_eq!(
        ok(call(&ctx, &c, "GET", "/api/membership-applications", None).await)
            .as_array()
            .unwrap()
            .len(),
        3
    );

    // con la delibera: le due a delibera entrano, quella al pagamento resta in attesa
    let done = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-applications/decisions",
        Some(bulk(Some("Verbale 3/2026"))),
    )
    .await);
    assert_eq!(done["approved"], 2);
    assert_eq!(
        done["skipped"],
        json!([{"id": apps[2], "reason": "membership.on_payment"}])
    );
    let left = ok(call(&ctx, &c, "GET", "/api/membership-applications", None).await);
    assert_eq!(left.as_array().unwrap().len(), 1);
    assert_eq!(left[0]["id"], apps[2]);
    let ids: Vec<Uuid> = apps[..2].iter().map(|a| a.parse().unwrap()).collect();
    let refs: Vec<String> =
        app::tenancy::run(ctx.tenant(&ctx.a).await, async || -> laravel::Result<_> {
            app::sql::query("select admission_ref from membership where application_id = any($1)")
                .bind(&ids)
                .scalar_all()
                .await
        })
        .await
        .unwrap();
    assert_eq!(refs, ["Verbale 3/2026", "Verbale 3/2026"]);

    // già decise: si saltano
    let again = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-applications/decisions",
        Some(json!({"application_ids": [apps[0]], "decided_on": today, "decision_ref": "x"})),
    )
    .await);
    assert_eq!(again["approved"], 0);
    assert_eq!(again["skipped"][0]["reason"], "not_found");
}

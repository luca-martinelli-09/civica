//! Offerte e iscrizioni: il grest d'esempio (settimane con posti propri, un laboratorio per
//! settimana senza doppioni), lista d'attesa che si svuota da sola, requisiti, finestre, e la
//! concorrenza sugli ultimi posti: 50 iscrizioni contemporanee su 5 posti.

use crate::common::{Ctx, login, send, setup};
use app::models::{
    Account, Charge, Enrollment, EnrollmentSuspension, FiscalDocument, Installment, IssuedDocument,
    LegalEntity, LegalEntityRegistration, Message, Offer, Payment, PrepaidEntry, Refund,
};
use app::sql::{self, Fetch as _};
use app::tenancy;
use laravel::db::{self, values};
use laravel::model::create;
use laravel::time::ToSpan;
use serde_json::{Value, json};

pub(crate) async fn call(
    ctx: &Ctx,
    cookie: &str,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> crate::common::Resp {
    send(&ctx.app, method, &ctx.a, path, Some(cookie), body).await
}

#[track_caller]
pub(crate) fn ok(r: crate::common::Resp) -> Value {
    assert!(r.status.is_success(), "{} {}", r.status, r.body);
    r.body
}

pub(crate) async fn person(ctx: &Ctx, c: &str, first: &str, birth: &str) -> String {
    ok(call(
        ctx,
        c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": first, "last_name": "Grest", "birth_date": birth})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Ente con un'unità e un tipo di offerta; restituisce (unità, tipo).
pub(crate) async fn structure(ctx: &Ctx, c: &str) -> (String, String) {
    let entity = ok(call(
        ctx,
        c,
        "POST",
        "/api/legal-entities",
        Some(json!({"code": "parrocchia", "name": "Parrocchia",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await)["id"]
        .clone();
    let unit = ok(call(
        ctx,
        c,
        "POST",
        "/api/units",
        Some(json!({"code": "oratorio", "name": "Oratorio",
        "legal_entity_id": entity, "active": true})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kind = ok(call(
        ctx,
        c,
        "POST",
        "/api/offer-types",
        Some(json!({"code": "grest", "name": "Grest", "delivery": "group"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    (unit, kind)
}

#[laravel::test]
async fn grest_con_settimane_e_laboratori(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "grest-2027", "name": "Grest 2027",
        "offer_type_id": kind, "section_id": unit, "capacity": 100, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/options"), Some(json!({"options": [
        {"code": "settimana", "label": "Settimana", "min_choices": 1, "max_choices": 2, "choices": [
            {"code": "s1", "label": "Prima settimana", "capacity": 2}, {"code": "s2", "label": "Seconda settimana", "price_cents": 5000}]},
        {"code": "laboratorio", "label": "Laboratorio", "min_choices": 1, "max_choices": 1, "per_choice_of": "settimana", "choices": [
            {"code": "s1-cucina", "label": "Cucina", "capacity": 1, "parent": "s1"},
            {"code": "s1-teatro", "label": "Teatro", "parent": "s1"},
            {"code": "s2-cucina", "label": "Cucina", "parent": "s2"}]}]}))).await);
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/offers/{offer}"), None).await);
    let choice = |code: &str| -> String {
        detail["options"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|o| o["choices"].as_array().unwrap().clone())
            .find(|ch| ch["code"] == code)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let path = format!("/api/offers/{offer}/enrollments");
    let enroll = |p: &str, choices: Vec<String>| json!({"person_id": p, "choices": choices});

    let kids: Vec<String> = futures_kids(&ctx, &c).await;
    let first = ok(call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(enroll(&kids[0], vec![choice("s1"), choice("s1-cucina")])),
    )
    .await);
    assert_eq!(first["status"], "active");
    let second = ok(call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(enroll(&kids[1], vec![choice("s1"), choice("s1-cucina")])),
    )
    .await);
    assert_eq!(
        second["status"], "waitlisted",
        "cucina della prima settimana piena"
    );
    let third = ok(call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(enroll(
            &kids[2],
            vec![
                choice("s1"),
                choice("s1-teatro"),
                choice("s2"),
                choice("s2-cucina"),
            ],
        )),
    )
    .await);
    assert_eq!(
        (third["status"].as_str(), third["amount_cents"].as_i64()),
        (Some("active"), Some(5000))
    );
    let fourth = ok(call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(enroll(&kids[3], vec![choice("s1"), choice("s1-teatro")])),
    )
    .await);
    assert_eq!(fourth["status"], "waitlisted", "prima settimana piena");

    let doubled = call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(enroll(
            &kids[4],
            vec![choice("s1"), choice("s1-cucina"), choice("s1-teatro")],
        )),
    )
    .await;
    assert_eq!(doubled.body["error"]["code"], "enrollment.choices_invalid");
    let orphan = call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(enroll(&kids[4], vec![choice("s1"), choice("s2-cucina")])),
    )
    .await;
    assert_eq!(
        orphan.body["error"]["code"], "enrollment.choices_invalid",
        "laboratorio di una settimana non scelta"
    );
    let again = call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(enroll(&kids[0], vec![choice("s2"), choice("s2-cucina")])),
    )
    .await;
    assert_eq!(again.body["error"]["code"], "enrollment.already_enrolled");

    // chi si ritira libera il posto: passa il primo in lista che ci sta con le sue scelte
    let withdrawn = ok(call(
        &ctx,
        &c,
        "POST",
        &format!(
            "/api/enrollments/{}/withdrawal",
            first["id"].as_str().unwrap()
        ),
        Some(json!({"reason": "Malattia"})),
    )
    .await);
    assert_eq!(withdrawn["promoted"], json!([second["id"]]));
    let list = ok(call(&ctx, &c, "GET", &path, None).await);
    let status_of = |id: &Value| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|e| &e["id"] == id)
            .unwrap()["status"]
            .clone()
    };
    assert_eq!(
        status_of(&fourth["id"]),
        "waitlisted",
        "la prima settimana è di nuovo piena"
    );

    // requisito bloccante: il grest è fino a 14 anni
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/requirements"), Some(json!({"requirements": [
        {"code": "eta", "name": "Fino a 14 anni", "condition": {"field": "person.age", "op": "lte", "value": 14}, "severity": "block"}]}))).await);
    let adult = person(&ctx, &c, "Adulto", "1980-01-01").await;
    let blocked = call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(enroll(&adult, vec![choice("s2"), choice("s2-cucina")])),
    )
    .await;
    assert_eq!(
        (
            blocked.body["error"]["code"].as_str(),
            blocked.body["error"]["detail"].as_str()
        ),
        (
            Some("enrollment.requirement_failed"),
            Some("Fino a 14 anni")
        )
    );

    // online valgono le finestre: chiusa adesso
    let mut closed =
        ok(call(&ctx, &c, "GET", &format!("/api/offers/{offer}"), None).await)["offer"].clone();
    closed["name"] = json!("Grest 2027");
    closed["enrollment_windows"] =
        json!([{"from": "2020-01-01T00:00:00Z", "to": "2020-02-01T00:00:00Z"}]);
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}"),
        Some(closed),
    )
    .await);
    let online = call(&ctx, &c, "POST", &path,
        Some(json!({"person_id": kids[4], "choices": [choice("s2"), choice("s2-cucina")], "channel": "online"}))).await;
    assert_eq!(online.body["error"]["code"], "enrollment.window_closed");
    let desk = ok(call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(enroll(&kids[4], vec![choice("s2"), choice("s2-cucina")])),
    )
    .await);
    assert_eq!(
        desk["status"], "active",
        "allo sportello la finestra non vale"
    );
    // l'anteprima di una regola conta anche le scelte a pagamento, come l'addebito
    let draft = json!({"code": "anteprima", "name": "Anteprima", "condition": {"all": []},
        "effect": {"percent": -10}, "combinable": true});
    let preview = ok(call(&ctx, &c, "POST", "/api/price-rules/preview", Some(draft)).await);
    let last = preview
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["enrollment_id"] == desk["id"])
        .unwrap();
    assert_eq!(
        (last["base_cents"].clone(), last["delta_cents"].clone()),
        (json!(5000), json!(-500))
    );
}

async fn futures_kids(ctx: &Ctx, c: &str) -> Vec<String> {
    let mut kids = vec![];
    for i in 0..5 {
        kids.push(person(ctx, c, &format!("Bimbo{i}"), "2017-05-01").await);
    }
    kids
}

#[laravel::test]
async fn cinquanta_iscrizioni_su_cinque_posti(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "gita", "name": "Gita al lago",
        "offer_type_id": kind, "section_id": unit, "capacity": 5, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut people = vec![];
    for i in 0..50 {
        people.push(person(&ctx, &c, &format!("P{i}"), "2012-01-01").await);
    }
    let path = format!("/api/offers/{offer}/enrollments");
    // tutte insieme, su compiti distinti: le transazioni si contendono davvero l'offerta
    let mut set = tokio::task::JoinSet::new();
    for p in people {
        let (app, slug, c, path) = (ctx.app.clone(), ctx.a.clone(), c.clone(), path.clone());
        set.spawn(async move {
            send(
                &app,
                "POST",
                &slug,
                &path,
                Some(&c),
                Some(json!({"person_id": p})),
            )
            .await
        });
    }
    let outcomes = set.join_all().await;
    let count = |s: &str| outcomes.iter().filter(|r| r.body["status"] == s).count();
    assert_eq!((count("active"), count("waitlisted")), (5, 45));
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/offers/{offer}"), None).await);
    assert_eq!(
        (
            detail["offer"]["taken"].as_i64(),
            detail["offer"]["waitlisted"].as_i64()
        ),
        (Some(5), Some(45))
    );
}

#[laravel::test]
async fn approvazione_e_ritiro_in_blocco(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "corso", "name": "Corso",
        "offer_type_id": kind, "section_id": unit, "capacity": 2, "waitlist_enabled": true,
        "requires_approval": true, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut ids = vec![];
    for name in ["Ada", "Bea", "Cio"] {
        let p = person(&ctx, &c, name, "1990-01-01").await;
        let e = ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": p})),
        )
        .await);
        ids.push((
            e["id"].as_str().unwrap().to_owned(),
            e["status"].as_str().unwrap().to_owned(),
        ));
    }
    assert_eq!(
        ids.iter().map(|(_, s)| s.as_str()).collect::<Vec<_>>(),
        ["pending_approval", "pending_approval", "waitlisted"]
    );
    let all: Vec<&str> = ids.iter().map(|(id, _)| id.as_str()).collect();
    let bulk = format!("/api/offers/{offer}/enrollments/bulk");
    let approved = ok(call(
        &ctx,
        &c,
        "POST",
        &bulk,
        Some(json!({"enrollment_ids": all, "action": "approve"})),
    )
    .await);
    assert_eq!(
        (approved["done"].clone(), approved["skipped"].clone()),
        (json!(2), json!([all[2]]))
    );

    let no_reason = call(
        &ctx,
        &c,
        "POST",
        &bulk,
        Some(json!({"enrollment_ids": [all[0]], "action": "withdraw"})),
    )
    .await;
    assert_eq!(no_reason.body["error"]["code"], "enrollment.bulk_invalid");
    let withdrawn = ok(call(
        &ctx,
        &c,
        "POST",
        &bulk,
        Some(json!({"enrollment_ids": [all[0]], "action": "withdraw", "reason": "Trasferito"})),
    )
    .await);
    assert_eq!(
        (withdrawn["done"].clone(), withdrawn["promoted"].clone()),
        (json!(1), json!([all[2]])),
        "il posto liberato va al primo in lista d'attesa"
    );
}

#[laravel::test]
async fn posto_liberato_offerto_a_tempo(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "masterclass", "name": "Masterclass",
        "offer_type_id": kind, "section_id": unit, "capacity": 1, "waitlist_enabled": true,
        "waitlist_offer_hours": 24, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mut ids = vec![];
    for name in ["Ada", "Bea", "Cio"] {
        let p = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/persons",
            Some(json!({"first_name": name, "last_name": "Tempo",
            "email": format!("{}@example.org", name.to_lowercase())})),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let e = ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": p})),
        )
        .await);
        ids.push(e["id"].as_str().unwrap().to_owned());
    }
    let withdrawn = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/enrollments/{}/withdrawal", ids[0]),
        Some(json!({"reason": "Rinuncia"})),
    )
    .await);
    assert_eq!(withdrawn["promoted"], json!([ids[1]]));
    let path = format!("/api/offers/{offer}/enrollments");
    let list = || async { ok(call(&ctx, &c, "GET", &path, None).await) };
    let status_of = |all: &Value, id: &str| {
        all.as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == id)
            .unwrap()["status"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let all = list().await;
    assert_eq!(status_of(&all, &ids[1]), "place_offered");
    assert!(
        all.as_array()
            .unwrap()
            .iter()
            .any(|e| e["id"] == ids[1].as_str() && e["place_offered_until"].is_string())
    );
    // il posto è tenuto per Bea: Cio non può averlo a mano
    let taken = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/enrollments/{}/acceptance", ids[2]),
        None,
    )
    .await;
    assert_eq!(taken.body["error"]["code"], "offer.full");

    // Bea non conferma in tempo: il posto passa a Cio
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        Enrollment::query()
            .filter(Enrollment::id.eq(ids[1].parse::<uuid::Uuid>().unwrap()))
            .update_values(values! { place_offered_until: db::raw!("now() - interval '1 minute'") })
            .await
    })
    .await
    .unwrap();
    assert!(app::actions::waitlist::expire_offers().await.unwrap() >= 1);
    let all = list().await;
    assert_eq!(
        (status_of(&all, &ids[1]), status_of(&all, &ids[2])),
        ("withdrawn".into(), "place_offered".into())
    );
    let accepted = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/enrollments/{}/acceptance", ids[2]),
        None,
    )
    .await);
    assert_eq!(accepted["status"], "active");

    let emails: Vec<String> = tenancy::run(tenant, async || {
        Ok::<_, laravel::Error>(
            Message::query()
                .filter(Message::template.eq("place-offered"))
                .order_by(Message::queued_at)
                .get()
                .await?
                .into_iter()
                .map(|m| m.recipient)
                .collect(),
        )
    })
    .await
    .unwrap();
    assert_eq!(emails, ["bea@example.org", "cio@example.org"]);
}

#[laravel::test]
async fn add_on_solo_con_l_iscrizione_principale(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let mut offers = vec![];
    for code in ["concerto", "workshop"] {
        offers.push(
            ok(call(
                &ctx,
                &c,
                "POST",
                "/api/offers",
                Some(json!({"code": code, "name": code,
            "offer_type_id": kind, "section_id": unit, "status": "published"})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    let (concert, workshop) = (&offers[0], &offers[1]);
    let set = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{concert}/addons"),
        Some(json!({"addon_offer_ids": [workshop]})),
    )
    .await;
    assert_eq!(set.status, 204);
    let (ada, bea) = (
        person(&ctx, &c, "Ada", "1990-01-01").await,
        person(&ctx, &c, "Bea", "1990-01-01").await,
    );
    let enroll = |offer: &str, who: &str, parent: Option<&str>| {
        (
            format!("/api/offers/{offer}/enrollments"),
            json!({"person_id": who, "parent_enrollment_id": parent}),
        )
    };
    let (path, body) = enroll(workshop, &ada, None);
    let alone = call(&ctx, &c, "POST", &path, Some(body)).await;
    assert_eq!(
        alone.body["error"]["code"],
        "enrollment.addon_parent_required"
    );
    let (path, body) = enroll(concert, &ada, None);
    let main = ok(call(&ctx, &c, "POST", &path, Some(body)).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (path, body) = enroll(workshop, &bea, Some(&main));
    let other = call(&ctx, &c, "POST", &path, Some(body)).await;
    assert_eq!(
        other.body["error"]["code"], "enrollment.addon_invalid",
        "l'add-on è della stessa persona"
    );
    let (path, body) = enroll(workshop, &ada, Some(&main));
    let addon = ok(call(&ctx, &c, "POST", &path, Some(body)).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let list = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/offers/{concert}/enrollments"),
        None,
    )
    .await);
    assert_eq!(list[0]["addons"], json!(["workshop"]));
    let withdrawn = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/enrollments/{main}/withdrawal"),
        Some(json!({"reason": "Rinuncia"})),
    )
    .await);
    assert_eq!(
        withdrawn["addons"],
        json!([addon]),
        "si propone il ritiro dell'add-on"
    );
}

#[laravel::test]
async fn listino_con_natura_dell_entrata(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let natures = ok(call(&ctx, &c, "GET", "/api/revenue-natures", None).await);
    assert_eq!(natures.as_array().unwrap().len(), 9);
    assert_eq!(
        (natures[0]["code"].clone(), natures[0]["treatment"].clone()),
        (json!("membership_fee"), json!("institutional"))
    );
    let category = |nature: &str| json!({"code": "corso-adulti", "name": "Quota corso adulti", "revenue_nature_code": nature});
    let bad = call(
        &ctx,
        &c,
        "PUT",
        "/api/revenue-categories",
        Some(category("inventata")),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "price.invalid");
    assert_eq!(
        call(
            &ctx,
            &c,
            "PUT",
            "/api/revenue-categories",
            Some(category("specific_consideration"))
        )
        .await
        .status,
        204
    );

    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "chitarra", "name": "Chitarra",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let path = format!("/api/offers/{offer}/prices");
    let neither = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!([{"code": "retta", "label": "Retta", "amount_cents": 1000}])),
    )
    .await;
    assert_eq!(
        neither.body["error"]["code"], "price.invalid",
        "serve una voce d'entrata o una natura"
    );
    let prices = json!([
        {"code": "iscrizione", "label": "Quota d'iscrizione", "amount_cents": 3000, "revenue_category": "corso-adulti"},
        {"code": "retta-soci", "label": "Retta soci", "amount_cents": 20000, "revenue_nature": "specific_consideration",
         "participant_category": "socio"},
        {"code": "retta", "label": "Retta", "amount_cents": 25000, "revenue_nature": "other_activities",
         "participant_category": "esterno"}
    ]);
    assert_eq!(call(&ctx, &c, "PUT", &path, Some(prices)).await.status, 204);
    let saved = ok(call(&ctx, &c, "GET", &path, None).await);
    assert_eq!(
        saved
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["code"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["iscrizione", "retta-soci", "retta"]
    );
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    let e = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": ada, "participant_category": "socio"})),
    )
    .await);
    assert_eq!(e["amount_cents"], 23000, "iscrizione più la retta dei soci");

    let exported = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/config/export",
        Some(&c),
        None,
    )
    .await;
    let yaml = String::from_utf8(exported.raw.clone()).unwrap();
    assert!(
        yaml.contains("revenue_categories:") && yaml.contains("retta-soci"),
        "{yaml}"
    );
}

#[laravel::test]
async fn addebiti_e_rate_dall_iscrizione(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let plan = json!({"code": "nove-rate", "name": "Nove rate", "lines": [
        {"share_bp": 10000, "due_rule": {"kind": "monthly", "day_of_month": 5, "count": 9}}]});
    assert_eq!(
        call(&ctx, &c, "PUT", "/api/installment-plans", Some(plan))
            .await
            .status,
        204
    );
    let bad = call(
        &ctx,
        &c,
        "PUT",
        "/api/installment-plans",
        Some(json!({"code": "rotto", "name": "Rotto",
        "lines": [{"share_bp": 5000, "due_rule": {"kind": "fixed", "date": "2027-01-01"}}]})),
    )
    .await;
    assert_eq!(
        bad.body["error"]["code"], "price.invalid",
        "le quote fanno 100%"
    );

    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(&ctx, &c, "POST", "/api/offers", Some(json!({"code": "pianoforte", "name": "Pianoforte",
        "offer_type_id": kind, "section_id": unit, "capacity": 1, "waitlist_enabled": true, "status": "published"}))).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/prices"), Some(json!([
        {"code": "iscrizione", "label": "Quota d'iscrizione", "amount_cents": 3000, "revenue_nature": "specific_consideration"},
        {"code": "retta", "label": "Retta", "amount_cents": 90000, "revenue_nature": "specific_consideration",
         "installment_plan": "nove-rate"}
    ]))).await);
    let (ada, bea) = (
        person(&ctx, &c, "Ada", "1990-01-01").await,
        person(&ctx, &c, "Bea", "1990-01-01").await,
    );
    let first = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": ada})),
    )
    .await);
    let second = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": bea})),
    )
    .await);
    assert_eq!(second["status"], "waitlisted");

    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ada}/charges"),
        None,
    )
    .await);
    let by_desc = |d: &str| {
        charges
            .as_array()
            .unwrap()
            .iter()
            .find(|x| x["description"] == d)
            .unwrap()
            .clone()
    };
    let tuition = by_desc("Retta");
    let rates = tuition["installments"].as_array().unwrap();
    assert_eq!(rates.len(), 9);
    assert_eq!(
        rates
            .iter()
            .map(|r| r["amount_cents"].as_i64().unwrap())
            .sum::<i64>(),
        90000
    );
    assert!(
        rates
            .iter()
            .all(|r| r["due_date"].as_str().unwrap().ends_with("-05"))
    );
    assert_eq!(
        by_desc("Quota d'iscrizione")["installments"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(tuition["revenue_name"], "Corrispettivo specifico");

    // in lista d'attesa niente addebiti; al posto liberato nascono
    let empty = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{bea}/charges"),
        None,
    )
    .await);
    assert_eq!(empty, json!([]));
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!(
            "/api/enrollments/{}/withdrawal",
            first["id"].as_str().unwrap()
        ),
        Some(json!({"reason": "Rinuncia"})),
    )
    .await);
    let promoted = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{bea}/charges"),
        None,
    )
    .await);
    assert_eq!(promoted.as_array().unwrap().len(), 2);

    // invariante: somma delle rate = listino + rettifiche, per ogni addebito
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let broken: i64 = tenancy::run(tenant, async || {
        sql::query(
            "select count(*) from charge c
             where c.list_amount_cents + (select coalesce(sum(amount_cents), 0) from charge_adjustment a where a.charge_id = c.id)
                   <> (select coalesce(sum(amount_cents), 0) from installment i where i.charge_id = c.id and i.cancelled_at is null)",
        )
        .scalar_one()
        .await
    })
    .await
    .unwrap();
    assert_eq!(broken, 0);
}

#[laravel::test]
async fn incassi_ripartiti_sulle_rate(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    ok(call(&ctx, &c, "PUT", "/api/installment-plans", Some(json!({"code": "tre-rate", "name": "Tre rate",
        "lines": [{"share_bp": 10000, "due_rule": {"kind": "monthly", "day_of_month": 10, "count": 3}}]}))).await);
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "solfeggio", "name": "Solfeggio",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/prices"), Some(json!([{"code": "retta", "label": "Retta",
        "amount_cents": 3000, "revenue_nature": "specific_consideration", "installment_plan": "tre-rate"}]))).await);
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": ada})),
    )
    .await);
    let charges_path = format!("/api/persons/{ada}/charges");
    let charges = || async { ok(call(&ctx, &c, "GET", &charges_path, None).await) };
    let rates = charges().await[0]["installments"].clone();
    let ids: Vec<&str> = rates
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    let pay = |amount: i64| {
        json!({"payer_person_id": ada, "method": "cash", "amount_cents": amount,
        "received_on": "2026-11-02", "installment_ids": ids})
    };

    let first = ok(call(&ctx, &c, "POST", "/api/payments", Some(pay(1500))).await);
    assert_eq!(first["settled"], 1);
    assert_eq!(first["receipt"]["number"], "2026/0001");
    let again = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/payments/{}/receipt", first["id"].as_str().unwrap()),
        None,
    )
    .await;
    assert_eq!(again.body["error"]["code"], "receipt.exists");
    let paid: Vec<i64> = charges().await[0]["installments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["paid_cents"].as_i64().unwrap())
        .collect();
    assert_eq!(paid, [1000, 500, 0], "dalla più vecchia");
    let over = call(&ctx, &c, "POST", "/api/payments", Some(pay(2000))).await;
    assert_eq!(over.body["error"]["code"], "payment.invalid");
    let wrong = call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": ada, "method": "card",
        "amount_cents": 100, "received_on": "2026-11-02", "installment_ids": ids})),
    )
    .await;
    assert_eq!(
        wrong.body["error"]["code"], "payment.invalid",
        "la carta passa dal provider"
    );
    let mut later = pay(1500);
    later["issue_receipt"] = json!(false);
    let second = ok(call(&ctx, &c, "POST", "/api/payments", Some(later)).await);
    assert!(second["receipt"].is_null());
    // le ricevute in blocco: chi l'ha già si salta
    let receipts = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments/receipts",
        Some(json!({"payment_ids": [second["id"], first["id"]]})),
    )
    .await);
    assert_eq!(receipts["done"], json!([second["id"]]));
    assert_eq!(
        receipts["skipped"],
        json!([{"id": first["id"], "reason": "receipt.exists"}])
    );
    let listed = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ada}/payments"),
        None,
    )
    .await);
    let numbers: std::collections::BTreeSet<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|p| p["receipt_number"].as_str())
        .collect();
    assert_eq!(
        numbers,
        ["2026/0001", "2026/0002"].into(),
        "numerazione senza buchi"
    );
    // dopo la ricevuta la natura dell'entrata non cambia più
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let locked = tenancy::run(tenant, async || {
        Charge::query()
            .filter(Charge::person_id.eq(ada.parse::<uuid::Uuid>().unwrap()))
            .update_values(values! { revenue_nature_code: "donation" })
            .await
    })
    .await;
    assert!(locked.is_err());
    let paid: i64 = charges().await[0]["installments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["paid_cents"].as_i64().unwrap())
        .sum();
    assert_eq!(paid, 3000);
    let payments = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ada}/payments"),
        None,
    )
    .await);
    assert_eq!(payments.as_array().unwrap().len(), 2);
    // ogni incasso dice su quali rate è andato; l'addebito da dove viene
    let installments: Vec<String> = charges().await[0]["installments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["id"].as_str().unwrap().to_owned())
        .collect();
    let allocated: i64 = payments
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|p| p["allocations"].as_array().unwrap().clone())
        .filter(|a| {
            installments
                .iter()
                .any(|i| a["installment_id"] == i.as_str())
        })
        .map(|a| a["amount_cents"].as_i64().unwrap())
        .sum();
    assert_eq!(allocated, 3000);
    assert_eq!(charges().await[0]["source"], "enrollment");
    assert!(charges().await[0]["offer_id"].is_string());
}

#[laravel::test]
async fn ricevute_col_prefisso_e_numero_iniziale(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "coro", "name": "Coro",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(json!([{"code": "retta", "label": "Retta",
        "amount_cents": 3000, "revenue_nature": "specific_consideration"}])),
    )
    .await);
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": ada})),
    )
    .await);
    let tenant = ctx.tenant(&ctx.a).await;
    let today = tenancy::run(tenant, async || tenancy::today().await)
        .await
        .unwrap();
    let year = chrono::Datelike::year(&today);
    let pay = async || {
        let ids: Vec<Value> = ok(call(
            &ctx,
            &c,
            "GET",
            &format!("/api/persons/{ada}/charges"),
            None,
        )
        .await)[0]["installments"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].clone())
            .collect();
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/payments",
            Some(json!({"payer_person_id": ada, "method": "cash",
            "amount_cents": 1000, "received_on": today.to_string(), "installment_ids": ids})),
        )
        .await)
    };
    let entity = || async {
        ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"][0].clone()
    };
    let e = entity().await;
    let id = e["id"].as_str().unwrap().to_owned();
    assert_eq!(e["next_receipt_number"], format!("{year}/0001"));

    // il prefisso arriva in minuscolo e si salva in maiuscolo; uno con spazi non va
    let mut body = json!({});
    for k in [
        "code",
        "name",
        "legal_form",
        "ets_branch",
        "tax_code",
        "vat_number",
        "address",
        "fiscal_year_start_month",
        "stamp_duty",
        "stamp_duty_text",
        "credit_validity_months",
        "sepa_iban",
        "admits_entity_members",
        "payment_instructions",
        "registrations",
    ] {
        body[k] = e[k].clone();
    }
    body["receipt_prefix"] = json!("b so");
    let path = format!("/api/legal-entities/{id}");
    let bad = call(&ctx, &c, "PUT", &path, Some(body.clone())).await;
    assert_eq!(
        bad.body["error"]["code"],
        "legal_entity.receipt_prefix_invalid"
    );
    body["receipt_prefix"] = json!(" bso ");
    ok(call(&ctx, &c, "PUT", &path, Some(body.clone())).await);
    assert_eq!(
        entity().await["next_receipt_number"],
        format!("BSO-{year}/0001")
    );

    // la serie riparte da 40 per seguire le ricevute fatte a mano; indietro no
    let counter = format!("/api/legal-entities/{id}/receipt-counter");
    ok(call(&ctx, &c, "PUT", &counter, Some(json!({"next": 40}))).await);
    let first = pay().await;
    assert_eq!(first["receipt"]["number"], format!("BSO-{year}/0040"));
    let back = call(&ctx, &c, "PUT", &counter, Some(json!({"next": 40}))).await;
    assert_eq!(back.status, 409, "il 40 è già emesso");
    assert_eq!(
        back.body["error"]["code"],
        "legal_entity.receipt_counter_backwards"
    );
    ok(call(&ctx, &c, "PUT", &counter, Some(json!({"next": 41}))).await);
    assert_eq!(
        entity().await["next_receipt_number"],
        format!("BSO-{year}/0041")
    );
    let payments = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ada}/payments"),
        None,
    )
    .await);
    assert_eq!(payments[0]["receipt_number"], format!("BSO-{year}/0040"));

    // lo storno sta nella serie della ricevuta, con la sua numerazione
    let receipt = first["receipt"]["id"].as_str().unwrap();
    let note = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/fiscal-documents/{receipt}/credit-note"),
        Some(json!({"reason": "Errore", "amount_cents": 500})),
    )
    .await);
    assert_eq!(note["number"], format!("BSO-{year}/0001"));

    // senza prefisso si torna alla serie di prima, che non ne sa nulla
    body["receipt_prefix"] = json!("");
    ok(call(&ctx, &c, "PUT", &path, Some(body)).await);
    let second = pay().await;
    assert_eq!(second["receipt"]["number"], format!("{year}/0001"));
}

#[laravel::test]
async fn promemoria_solleciti_e_scadenze(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let entity = ok(call(&ctx, &c, "GET", "/api/branding", None).await)[0]["legal_entity_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let path = format!("/api/legal-entities/{entity}/dunning-policy");
    let bad = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"policy": {"notices": [{"days_after": 0}]}})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "price.invalid");
    let bad_fee = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"policy": {"late_fee": {"after_days": 7, "amount_cents": 0}}})),
    )
    .await;
    assert_eq!(bad_fee.body["error"]["code"], "price.invalid");
    let policy = json!({"reminders": [{"days_before": 0}], "notices": [{"days_after": 7}], "escalate_after_days": 5,
        "late_fee": {"after_days": 7, "amount_cents": 500}});
    assert_eq!(
        call(&ctx, &c, "PUT", &path, Some(json!({"policy": policy})))
            .await
            .status,
        204
    );

    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "coro", "name": "Coro",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(json!([{"code": "quota", "label": "Quota",
        "amount_cents": 4000, "revenue_nature": "specific_consideration"}])),
    )
    .await);
    let ada = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ada", "last_name": "Coro",
        "birth_date": "1990-01-01", "email": "ada.coro@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": ada})),
    )
    .await);

    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let emails = |tenant: uuid::Uuid| async move {
        tenancy::run(tenant, async || {
            sql::query(
                "select template from message where recipient = 'ada.coro@example.org'
                     and template <> 'enrollment-summary' order by queued_at",
            )
            .scalar_all::<String>()
            .await
        })
        .await
        .unwrap()
    };
    // la rata scade oggi: promemoria, una volta sola
    app::actions::dunning::send_notices_for(Some(tenant))
        .await
        .unwrap();
    app::actions::dunning::send_notices_for(Some(tenant))
        .await
        .unwrap();
    assert_eq!(emails(tenant).await, ["installment-due"]);

    // l'anteprima con una politica da provare: il sollecito fra tre giorni; il promemoria è già partito
    let preview = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/reminders/preview",
        Some(json!({"days": 7, "legal_entity_id": entity,
                    "policy": {"reminders": [{"days_before": 0}], "notices": [{"days_after": 3}]}})),
    )
    .await);
    let mine: Vec<&Value> = preview
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["person_id"] == ada.as_str())
        .collect();
    assert_eq!(mine.len(), 1, "{preview}");
    assert_eq!(mine[0]["template"], "installment-overdue");
    assert_eq!(mine[0]["recipients"], json!(["ada.coro@example.org"]));
    assert_eq!(mine[0]["left_cents"], 4000);

    // dieci giorni dopo: sollecito, e la rata è da segnalare al responsabile
    tenancy::run(tenant, async || {
        Installment::query()
            .update_values(values! {
                due_date: db::raw!("(now() at time zone 'Europe/Rome')::date - 10")
            })
            .await
    })
    .await
    .unwrap();
    app::actions::dunning::send_notices_for(Some(tenant))
        .await
        .unwrap();
    app::actions::dunning::send_notices_for(Some(tenant))
        .await
        .unwrap();
    assert_eq!(
        emails(tenant).await,
        ["installment-due", "installment-overdue"]
    );
    // il responsabile riceve l'elenco una volta; la mora nasce una volta, e non ne genera altra
    let escalations: Vec<String> = tenancy::run(tenant, async || {
        sql::query(
            "select payload ->> 'list' from message where template = 'dunning-escalation' and recipient = 'anna@example.org'",
        )
        .scalar_all()
        .await
    })
    .await
    .unwrap();
    assert_eq!(escalations.len(), 1);
    assert!(escalations[0].contains("Ada Coro"), "{}", escalations[0]);
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ada}/charges"),
        None,
    )
    .await);
    // la mora è una rettifica sullo stesso addebito, con una rata in più: la rata in ritardo resta com'è
    assert_eq!(charges.as_array().unwrap().len(), 1);
    assert_eq!(charges[0]["adjustments_cents"], 500);
    let amounts: Vec<i64> = charges[0]["installments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["cancelled"] == false)
        .map(|r| r["amount_cents"].as_i64().unwrap())
        .collect();
    assert_eq!(amounts, [4000, 500]);
    let due = ok(call(&ctx, &c, "GET", "/api/installments/due", None).await)["items"].clone();
    let row = due
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["person_id"] == ada.as_str())
        .unwrap()
        .clone();
    assert_eq!(
        (
            row["days_late"].clone(),
            row["escalated"].clone(),
            row["left_cents"].clone()
        ),
        (json!(10), json!(true), json!(4000))
    );

    // sollecito subito dallo scadenzario, poi pagata in blocco: niente più avvisi né scadenze
    let id = row["id"].as_str().unwrap();
    let batch = |body: Value| {
        let (ctx, c) = (&ctx, c.clone());
        async move { ok(call(ctx, &c, "POST", "/api/installments/batch", Some(body)).await) }
    };
    let reminded = batch(json!({"installment_ids": [id], "action": "remind"})).await;
    assert_eq!(reminded["done"], json!([id]));
    assert_eq!(
        emails(tenant).await,
        [
            "installment-due",
            "installment-overdue",
            "installment-overdue"
        ]
    );
    let paid = batch(
        json!({"installment_ids": [id], "action": "pay", "method": "cash",
        "received_on": "2026-11-02"}),
    )
    .await;
    assert_eq!(paid["done"], json!([id]));
    let again = batch(json!({"installment_ids": [id], "action": "remind"})).await;
    assert_eq!(again["skipped"][0]["reason"], "payment.invalid");
    let due = ok(call(&ctx, &c, "GET", "/api/installments/due", None).await)["items"].clone();
    assert!(due.as_array().unwrap().iter().all(|r| r["id"] != id));
}

#[laravel::test]
async fn avviso_in_blocco_una_email_per_destinatario(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "banda", "name": "Banda",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/prices"), Some(json!([
        {"code": "corso", "label": "Corso", "amount_cents": 27000, "revenue_nature": "specific_consideration"},
        {"code": "tessera", "label": "Tessera", "amount_cents": 500, "revenue_nature": "specific_consideration"}
    ]))).await);
    let mom = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Mamma", "last_name": "Banda",
        "birth_date": "1980-01-01", "email": "mamma.banda@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // due figli seguiti dalla stessa mamma e un adulto senza email
    let mut people = vec![];
    for (name, birth) in [
        ("Uno", "2014-01-01"),
        ("Due", "2016-01-01"),
        ("Senza", "1990-01-01"),
    ] {
        let p = person(&ctx, &c, name, birth).await;
        if name != "Senza" {
            ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mom, "ward_id": p, "kind": "parent",
                "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
        }
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": p})),
        )
        .await);
        people.push(p);
    }
    let due =
        ok(call(&ctx, &c, "GET", "/api/installments/due?entro=365", None).await)["items"].clone();
    let ids: Vec<String> = due
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| people.iter().any(|p| r["person_id"] == p.as_str()))
        .map(|r| r["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(ids.len(), 6, "{due}");

    // l'anteprima conta senza mandare: 4 rate di 2 persone in una email, 2 saltate senza email
    let preview = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/installments/batch/reminder-preview",
        Some(json!({"installment_ids": ids})),
    )
    .await);
    assert_eq!(
        (
            &preview["installments"],
            &preview["people"],
            &preview["emails"]
        ),
        (&json!(4), &json!(2), &json!(1)),
        "{preview}"
    );
    assert_eq!(preview["skipped"].as_array().unwrap().len(), 2);
    assert_eq!(preview["skipped"][0]["reason"], "contact.email_invalid");
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let sent = |tenant: uuid::Uuid| async move {
        tenancy::run(tenant, async || {
            sql::query(
                "select template, payload ->> 'list', payload ->> 'total' from message
                 where recipient = 'mamma.banda@example.org' and template like 'installment%' order by queued_at",
            )
            .all::<(String, Option<String>, Option<String>)>()
            .await
        })
        .await
        .unwrap()
    };
    assert!(sent(tenant).await.is_empty());

    // l'avviso: una sola email alla mamma, con le rate di entrambi i figli e il totale
    let out = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/installments/batch",
        Some(json!({"installment_ids": ids, "action": "remind"})),
    )
    .await);
    assert_eq!(out["done"].as_array().unwrap().len(), 4, "{out}");
    assert_eq!(out["skipped"].as_array().unwrap().len(), 2);
    let mails = sent(tenant).await;
    assert_eq!(mails.len(), 1, "{mails:?}");
    let (template, list, total) = &mails[0];
    assert_eq!(template, "installments-summary");
    assert_eq!(total.as_deref(), Some("550,00"));
    let list = list.as_deref().unwrap();
    assert!(
        list.contains("Uno Grest · 275,00 €") && list.contains("Due Grest · 275,00 €"),
        "{list}"
    );
    assert!(list.contains("- Corso: 270,00 €"), "{list}");
}

/// Un genitore paga per due figli: nella scheda di ciascun figlio solo l'incasso che lo riguarda,
/// anche quando il ritiro l'ha liberato da tutte le rate; nella scheda del genitore tutti e due.
#[laravel::test]
async fn incassi_del_tutore_solo_sul_figlio_giusto(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    ok(call(&ctx, &c, "PUT", "/api/installment-plans", Some(json!({"code": "tre", "name": "Tre rate",
        "lines": [{"share_bp": 10000, "due_rule": {"kind": "monthly", "day_of_month": 5, "count": 3}}]}))).await);
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "flauto", "name": "Flauto",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/prices"), Some(json!([{"code": "retta", "label": "Retta",
        "amount_cents": 9000, "revenue_nature": "specific_consideration", "installment_plan": "tre"}]))).await);
    let mom = person(&ctx, &c, "Mamma", "1980-01-01").await;
    let mut kids = vec![];
    for name in ["Anna", "Samuele"] {
        let kid = person(&ctx, &c, name, "2014-01-01").await;
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/guardianships",
            Some(json!({"guardian_id": mom, "ward_id": kid,
            "kind": "parent", "can_view": true, "can_enroll": true, "can_pay": true,
            "receives_communications": true, "can_sign": true})),
        )
        .await);
        let enrollment = ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": kid})),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let rates = ok(call(
            &ctx,
            &c,
            "GET",
            &format!("/api/persons/{kid}/charges"),
            None,
        )
        .await)[0]["installments"]
            .clone();
        kids.push((kid, enrollment, rates));
    }
    // per Anna la prima rata, per Samuele la terza
    let mut paid = vec![];
    for ((_, _, rates), rate) in kids.iter().zip([0, 2]) {
        paid.push(
            ok(call(
                &ctx,
                &c,
                "POST",
                "/api/payments",
                Some(json!({"payer_person_id": mom, "method": "bank_transfer",
                "amount_cents": 3000, "received_on": "2026-11-02",
                "installment_ids": [rates[rate]["id"]]})),
            )
            .await)["id"]
                .clone(),
        );
    }
    let ids = |person: &str| {
        let path = format!("/api/persons/{person}/payments");
        let (ctx, c) = (&ctx, &c);
        async move {
            let mut ids: Vec<Value> = ok(call(ctx, c, "GET", &path, None).await)
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p["id"].clone())
                .collect();
            ids.sort_by_key(|id| id.to_string());
            ids
        }
    };
    let mut both = paid.clone();
    both.sort_by_key(|id| id.to_string());
    assert_eq!(ids(&kids[0].0).await, [paid[0].clone()]);
    assert_eq!(ids(&kids[1].0).await, [paid[1].clone()]);
    assert_eq!(ids(&mom).await, both);

    // Samuele si ritira dalla seconda rata: la terza si annulla e il suo incasso resta senza rate,
    // ma si vede ancora nella sua scheda e non in quella di Anna
    let (samuele, enrollment, rates) = &kids[1];
    let withdrawn = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/enrollments/{enrollment}/withdrawal"),
        Some(json!({"reason": "Trasferimento", "effective_on": rates[1]["due_date"]})),
    )
    .await);
    assert_eq!(withdrawn["released_cents"], 3000);
    assert_eq!(ids(samuele).await, [paid[1].clone()]);
    assert_eq!(ids(&kids[0].0).await, [paid[0].clone()]);
    assert_eq!(ids(&mom).await, both);
}

#[laravel::test]
async fn ritiro_rimborso_e_credito(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    ok(call(&ctx, &c, "PUT", "/api/installment-plans", Some(json!({"code": "nove", "name": "Nove rate",
        "lines": [{"share_bp": 10000, "due_rule": {"kind": "monthly", "day_of_month": 5, "count": 9}}]}))).await);
    let (unit, kind) = structure(&ctx, &c).await;
    let mut offers = vec![];
    for (code, cents, plan) in [("violino", 9000, Some("nove")), ("estate", 500, None)] {
        let id = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/offers",
            Some(json!({"code": code, "name": code,
            "offer_type_id": kind, "section_id": unit, "status": "published"})),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        ok(call(&ctx, &c, "PUT", &format!("/api/offers/{id}/prices"), Some(json!([{"code": "retta", "label": "Retta",
            "amount_cents": cents, "revenue_nature": "specific_consideration", "installment_plan": plan}]))).await);
        offers.push(id);
    }
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    let main = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{}/enrollments", offers[0]),
        Some(json!({"person_id": ada})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let charges_path = format!("/api/persons/{ada}/charges");
    let rates = ok(call(&ctx, &c, "GET", &charges_path, None).await)[0]["installments"].clone();
    let ids: Vec<&str> = rates
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    let paid = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": ada, "method": "cash",
        "amount_cents": 3000, "received_on": "2026-11-02", "installment_ids": &ids[..3]})),
    )
    .await);

    // ritiro dalla scadenza della seconda rata: dalla terza in poi si annulla, la terza era pagata
    let effective = rates[1]["due_date"].as_str().unwrap();
    let preview_path =
        format!("/api/enrollments/{main}/withdrawal-preview?effective_on={effective}");
    let preview = ok(call(&ctx, &c, "GET", &preview_path, None).await);
    assert_eq!(
        (
            preview["paid_cents"].clone(),
            preview["released_cents"].clone(),
            preview["cancelled_cents"].clone(),
            preview["pro_rata_cents"].clone()
        ),
        (json!(3000), json!(1000), json!(6000), Value::Null),
        "senza le date dell'offerta niente pro-rata"
    );
    // goduti 10 giorni su 90: si tiene un nono di 90 €, il resto del pagato si propone di rimborsarlo
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        let effective: laravel::time::civil::Date = effective.parse().unwrap();
        Offer::query()
            .filter(Offer::id.eq(offers[0].parse::<uuid::Uuid>().unwrap()))
            .update_values(values! {
                starts_on: effective - 10_i32.days(),
                ends_on: effective + 80_i32.days(),
            })
            .await
    })
    .await
    .unwrap();
    let preview = ok(call(&ctx, &c, "GET", &preview_path, None).await);
    assert_eq!(preview["pro_rata_cents"], 2000);
    let withdrawn = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/enrollments/{main}/withdrawal"),
        Some(json!({"reason": "Trasferimento", "effective_on": effective})),
    )
    .await);
    assert_eq!(withdrawn["released_cents"], 1000);
    let charge = ok(call(&ctx, &c, "GET", &charges_path, None).await)[0].clone();
    let alive: Vec<i64> = charge["installments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["cancelled"] == false)
        .map(|r| r["amount_cents"].as_i64().unwrap())
        .collect();
    assert_eq!(alive, [1000, 1000]);
    assert_eq!(
        charge["list_amount_cents"].as_i64().unwrap()
            + charge["adjustments_cents"].as_i64().unwrap(),
        2000,
        "somma delle rate = listino + rettifiche"
    );

    // il credito dell'entità vale 12 mesi
    tenancy::run(tenant, async || {
        LegalEntity::query()
            .update_values(values! { credit_validity_months: 12_i16 })
            .await
    })
    .await
    .unwrap();

    // l'importo libero va a credito; più del libero non si rimborsa
    let refund = format!("/api/payments/{}/refund", paid["id"].as_str().unwrap());
    let over = call(
        &ctx,
        &c,
        "POST",
        &refund,
        Some(json!({"amount_cents": 1500, "method": "cash", "reason": "Ritiro"})),
    )
    .await;
    assert_eq!(over.body["error"]["code"], "payment.invalid");
    ok(call(
        &ctx,
        &c,
        "POST",
        &refund,
        Some(json!({"amount_cents": 1000, "method": "credit", "reason": "Ritiro"})),
    )
    .await);
    let credit = ok(call(&ctx, &c, "GET", &format!("/api/persons/{ada}/credit"), None).await);
    assert_eq!(credit[0]["balance_cents"], 1000);

    // il credito paga la rata di un'altra iscrizione, senza nuova ricevuta
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{}/enrollments", offers[1]),
        Some(json!({"person_id": ada})),
    )
    .await);
    let summer = ok(call(&ctx, &c, "GET", &charges_path, None).await)
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["offer_name"] == "estate")
        .unwrap()["installments"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let with_credit = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": ada, "method": "credit",
        "amount_cents": 500, "received_on": "2026-11-02", "installment_ids": [summer]})),
    )
    .await);
    assert!(with_credit["receipt"].is_null());
    let credit = ok(call(&ctx, &c, "GET", &format!("/api/persons/{ada}/credit"), None).await);
    assert_eq!(credit[0]["balance_cents"], 500);
    let too_much = call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": ada, "method": "credit",
        "amount_cents": 600, "received_on": "2026-11-02", "installment_ids": &ids[..2]})),
    )
    .await;
    assert_eq!(too_much.body["error"]["code"], "payment.invalid");

    // il carico scadeva tra un anno: se è passato, i 500 rimasti decadono una volta sola
    let (expires, rome): (Option<chrono::NaiveDate>, chrono::NaiveDate) =
        tenancy::run(tenant, async || {
            let entry = PrepaidEntry::query()
                .filter(PrepaidEntry::origin.eq("refund"))
                .first_or_fail()
                .await?;
            let rome = sql::query("select (now() at time zone 'Europe/Rome')::date")
                .scalar_one()
                .await?;
            Ok::<_, laravel::Error>((entry.expires_on.map(app::support::time::to_naive), rome))
        })
        .await
        .unwrap();
    // la scadenza parte dal giorno italiano del carico, anche dopo la mezzanotte UTC
    assert_eq!(expires, Some(rome + chrono::Months::new(12)));
    // i movimenti non si modificano: si sposta la data come proprietario del database
    // (un solo punto resta sulla connessione owner: `run` usa sempre app_user)
    let mut owner = app::tenancy::begin(&ctx.owner, tenant).await.unwrap();
    sqlx::query("update prepaid_entry set expires_on = (now() at time zone 'Europe/Rome')::date - 1 where origin = 'refund'")
        .execute(&mut *owner)
        .await
        .unwrap();
    owner.commit().await.unwrap();
    assert_eq!(app::actions::credit::expire().await.unwrap(), 500);
    app::actions::credit::expire().await.unwrap();
    let credit = ok(call(&ctx, &c, "GET", &format!("/api/persons/{ada}/credit"), None).await);
    assert_eq!(credit[0]["balance_cents"], 0);

    // la quadratura con le ricevute regge passaggi a credito e pagamenti col credito
    let entity = ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let o = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/revenue/overview?legal_entity_id={entity}&from=2000-01-01&to=2100-12-31"),
        None,
    )
    .await);
    let cents = |k: &str| o[k].as_i64().unwrap();
    assert!(
        cents("to_credit_cents") > 0 && cents("unreceipted_cents") > 0,
        "{o}"
    );
    assert_eq!(
        cents("receipts_cents")
            - cents("refunded_cents")
            - cents("to_credit_cents")
            - cents("free_cents")
            + cents("unreceipted_cents"),
        cents("collected_cents"),
        "{o}"
    );
}

#[laravel::test]
async fn regole_di_prezzo_fratelli_e_cumulabili(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let rule = |code: &str, condition: Value, effect: Value, combinable: bool| json!({"code": code, "name": code, "condition": condition, "effect": effect, "combinable": combinable});
    let bad = call(
        &ctx,
        &c,
        "PUT",
        "/api/price-rules",
        Some(rule(
            "rotta",
            json!({"all": []}),
            json!({"tiers": {"by": "person.city", "steps": [{"from": 1, "percent": -10}]}}),
            true,
        )),
    )
    .await;
    assert_eq!(
        bad.body["error"]["code"], "price.invalid",
        "scaglioni solo su un campo numerico"
    );
    for r in [
        rule(
            "fratelli",
            json!({"all": []}),
            json!({"tiers": {"by": "enrollment.siblings",
            "steps": [{"from": 1, "percent": -10}, {"from": 2, "percent": -20}]}}),
            true,
        ),
        rule(
            "soci",
            json!({"field": "enrollment.category", "op": "eq", "value": "socio"}),
            json!({"percent": -5}),
            true,
        ),
        rule(
            "borsa",
            json!({"field": "enrollment.category", "op": "eq", "value": "borsa"}),
            json!({"percent": -30}),
            false,
        ),
    ] {
        let saved = call(&ctx, &c, "PUT", "/api/price-rules", Some(r)).await;
        assert_eq!(saved.status, 204, "{}", saved.body);
    }
    let (unit, kind) = structure(&ctx, &c).await;
    let grest = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "grest-prezzi", "name": "Grest",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{grest}/prices"), Some(json!([
        {"code": "settimana", "label": "Settimana", "amount_cents": 10000, "revenue_nature": "specific_consideration"},
        {"code": "assicurazione", "label": "Assicurazione", "amount_cents": 1000, "revenue_nature": "specific_consideration",
         "discountable": false}
    ]))).await);
    let mom = person(&ctx, &c, "Mamma", "1980-01-01").await;
    let mut amounts = vec![];
    for (name, category) in [
        ("Uno", None),
        ("Due", None),
        ("Tre", Some("socio")),
        ("Quattro", Some("borsa")),
    ] {
        let kid = person(&ctx, &c, name, "2016-01-01").await;
        ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": mom, "ward_id": kid, "kind": "parent",
            "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
        let e = ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{grest}/enrollments"),
            Some(json!({"person_id": kid, "participant_category": category})),
        )
        .await);
        amounts.push(e["amount_cents"].as_i64().unwrap());
    }
    // pieno; -10%; -20% e -5% da socio; la borsa (-30%) batte i fratelli (-20%). L'assicurazione resta intera
    assert_eq!(amounts, [11000, 10000, 8500, 8000]);

    // anteprima di una regola non salvata sulle iscrizioni esistenti
    let draft = rule(
        "prova",
        json!({"field": "enrollment.siblings", "op": "gte", "value": 1}),
        json!({"percent": -10}),
        true,
    );
    let preview = ok(call(&ctx, &c, "POST", "/api/price-rules/preview", Some(draft)).await);
    let of = |name: &str| {
        preview
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["person_name"].as_str().unwrap().starts_with(name))
            .unwrap()
            .clone()
    };
    assert_eq!(
        (
            of("Uno")["matches"].clone(),
            of("Uno")["delta_cents"].clone()
        ),
        (json!(false), json!(0))
    );
    assert_eq!(
        (
            of("Due")["base_cents"].clone(),
            of("Due")["delta_cents"].clone()
        ),
        (json!(10000), json!(-1000))
    );
    let formula = rule(
        "formula",
        json!({"all": []}),
        json!({"formula": "-(enrollment.siblings * 500)"}),
        true,
    );
    let preview = ok(call(&ctx, &c, "POST", "/api/price-rules/preview", Some(formula)).await);
    let due = preview
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["person_name"].as_str().unwrap().starts_with("Due"))
        .unwrap()
        .clone();
    assert_eq!(due["delta_cents"], -500);
    let saved = ok(call(&ctx, &c, "GET", "/api/price-rules", None).await);
    assert!(
        saved
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["code"] != "prova")
    );

    let exported = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/config/export",
        Some(&c),
        None,
    )
    .await;
    let yaml = String::from_utf8(exported.raw.clone()).unwrap();
    assert!(
        yaml.contains("price_rules:") && yaml.contains("enrollment.siblings"),
        "{yaml}"
    );
}

#[laravel::test]
async fn sconto_familiari_stessa_stagione_e_residenza(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let rule = json!({"code": "familiari", "name": "Familiari", "combinable": true,
        "condition": {"field": "enrollment.siblings", "op": "gte", "value": 1}, "effect": {"amount": -2000}});
    let saved = call(&ctx, &c, "PUT", "/api/price-rules", Some(rule)).await;
    assert_eq!(saved.status, 204, "{}", saved.body);
    let (unit, kind) = structure(&ctx, &c).await;
    let mut offers = vec![];
    for year in [2025, 2026] {
        let season = json!({"code": format!("{year}"), "starts_on": format!("{year}-09-01"),
            "ends_on": format!("{}-08-31", year + 1), "status": "open"});
        let season = ok(call(&ctx, &c, "POST", "/api/seasons", Some(season)).await)["id"].clone();
        let offer = json!({"code": format!("corso-{year}"), "name": "Corso", "offer_type_id": kind,
            "section_id": unit, "season_id": season, "status": "published"});
        let offer = ok(call(&ctx, &c, "POST", "/api/offers", Some(offer)).await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        ok(call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/offers/{offer}/prices"),
            Some(json!([{"code": "corso",
            "label": "Corso", "amount_cents": 10000, "revenue_nature": "specific_consideration"}])),
        )
        .await);
        offers.push(offer);
    }
    let mut amounts = vec![];
    for (name, street, postal_code, offer) in [
        ("Madre", Some("Via Roma, 12"), Some("37060"), 0),
        // la madre è iscritta solo l'anno prima
        ("Figlio", Some("via roma 12"), Some("37060"), 1),
        // stessa residenza, scritta in un altro modo, stessa stagione
        ("Padre", Some("VIA ROMA  12"), Some("37060"), 1),
        // senza «via» davanti
        ("Zia", Some("Roma 12"), Some("37060"), 1),
        // altro civico, altro CAP, via senza civico, niente indirizzo
        ("Vicino", Some("Via Roma 1/2"), Some("37060"), 1),
        ("Lontano", Some("Via Roma 12"), Some("37100"), 1),
        ("Vago", Some("Via Verdi"), Some("37060"), 1),
        ("Vaga", Some("Via Verdi"), Some("37060"), 1),
        ("Ignoto", None, None, 1),
        ("Ignota", None, None, 1),
    ] {
        let person = json!({"first_name": name, "last_name": name, "birth_date": "1980-01-01",
            "street": street, "postal_code": postal_code});
        let person = ok(call(&ctx, &c, "POST", "/api/persons", Some(person)).await)["id"].clone();
        let path = format!("/api/offers/{}/enrollments", offers[offer]);
        let e = ok(call(&ctx, &c, "POST", &path, Some(json!({"person_id": person}))).await);
        amounts.push((name, e["amount_cents"].as_i64().unwrap()));
    }
    let discounted: Vec<_> = amounts.iter().filter(|a| a.1 != 10000).collect();
    assert_eq!(
        discounted,
        [&("Padre", 8000), &("Zia", 8000)],
        "{amounts:?}"
    );
}

#[laravel::test]
async fn trasferimento_a_meta_anno(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    ok(call(&ctx, &c, "PUT", "/api/installment-plans", Some(json!({"code": "nove", "name": "Nove rate",
        "lines": [{"share_bp": 10000, "due_rule": {"kind": "monthly", "day_of_month": 5, "count": 9}}]}))).await);
    let (unit, kind) = structure(&ctx, &c).await;
    let mut offers = vec![];
    for (code, cents) in [("base", 9000), ("avanzato", 18000)] {
        let id = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/offers",
            Some(json!({"code": code, "name": code,
            "offer_type_id": kind, "section_id": unit, "status": "published"})),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        ok(call(&ctx, &c, "PUT", &format!("/api/offers/{id}/prices"), Some(json!([{"code": "retta", "label": "Retta",
            "amount_cents": cents, "revenue_nature": "specific_consideration", "installment_plan": "nove"}]))).await);
        offers.push(id);
    }
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    let first = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{}/enrollments", offers[0]),
        Some(json!({"person_id": ada})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let charges_path = format!("/api/persons/{ada}/charges");
    let rates = ok(call(&ctx, &c, "GET", &charges_path, None).await)[0]["installments"].clone();
    let ids: Vec<&str> = rates
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": ada, "method": "cash",
        "amount_cents": 2000, "received_on": "2026-11-02", "installment_ids": &ids[..2]})),
    )
    .await);

    let moved = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/enrollments/{first}/transfer"),
        Some(json!({"offer_id": offers[1], "effective_on": rates[1]["due_date"]})),
    )
    .await);
    assert_eq!(moved["difference_cents"], 9000);
    let charge = ok(call(&ctx, &c, "GET", &charges_path, None).await)[0].clone();
    assert_eq!(
        charge["offer_name"], "avanzato",
        "l'addebito segue la nuova iscrizione"
    );
    let alive: Vec<(i64, i64)> = charge["installments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["cancelled"] == false)
        .map(|r| {
            (
                r["amount_cents"].as_i64().unwrap(),
                r["paid_cents"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        alive.len(),
        9,
        "le due pagate restano, le sette da pagare si rifanno"
    );
    assert_eq!(alive.iter().map(|a| a.0).sum::<i64>(), 18000);
    assert_eq!(alive.iter().map(|a| a.1).sum::<i64>(), 2000);
    assert_eq!(
        charge["list_amount_cents"].as_i64().unwrap()
            + charge["adjustments_cents"].as_i64().unwrap(),
        18000
    );

    // storico: la vecchia è trasferita, la nuova la richiama
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let (old, new) = tenancy::run(tenant, async || {
        Ok::<_, laravel::Error>((
            Enrollment::find_or_fail(first.parse::<uuid::Uuid>().unwrap()).await?,
            Enrollment::find_or_fail(moved["id"].as_str().unwrap().parse::<uuid::Uuid>().unwrap())
                .await?,
        ))
    })
    .await
    .unwrap();
    assert_eq!(
        (
            old.status.as_str(),
            new.transferred_from_enrollment_id.map(|l| l.to_string())
        ),
        ("transferred", Some(first.clone()))
    );

    // tutto pagato e verso un'offerta che costa meno: la differenza riduce le rate pagate più
    // lontane e torna libera sull'incasso
    let bea = person(&ctx, &c, "Bea", "1990-01-01").await;
    let rich = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{}/enrollments", offers[1]),
        Some(json!({"person_id": bea})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let bea_path = format!("/api/persons/{bea}/charges");
    let bea_rates = ok(call(&ctx, &c, "GET", &bea_path, None).await)[0]["installments"].clone();
    let all: Vec<&str> = bea_rates
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": bea, "method": "cash",
        "amount_cents": 18000, "received_on": "2026-11-02", "installment_ids": all})),
    )
    .await);
    let down = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/enrollments/{rich}/transfer"),
        Some(json!({"offer_id": offers[0], "effective_on": bea_rates[1]["due_date"]})),
    )
    .await);
    assert_eq!(
        (
            down["difference_cents"].clone(),
            down["released_cents"].clone()
        ),
        (json!(-9000), json!(9000))
    );
    let charge = ok(call(&ctx, &c, "GET", &bea_path, None).await)[0].clone();
    let alive: Vec<(i64, i64)> = charge["installments"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["cancelled"] == false)
        .map(|r| {
            (
                r["amount_cents"].as_i64().unwrap(),
                r["paid_cents"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(alive.iter().map(|a| a.0).sum::<i64>(), 9000);
    assert_eq!(alive.iter().map(|a| a.1).sum::<i64>(), 9000);
    let payments = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{bea}/payments"),
        None,
    )
    .await);
    assert_eq!(
        payments[0]["available_cents"], 9000,
        "da rimborsare o mettere a credito"
    );
    // il denaro restituito storna la ricevuta con una nota di credito collegata
    let refunded = ok(call(
        &ctx,
        &c,
        "POST",
        &format!(
            "/api/payments/{}/refund",
            payments[0]["id"].as_str().unwrap()
        ),
        Some(json!({"amount_cents": 9000, "method": "cash", "reason": "Passaggio al corso base"})),
    )
    .await);
    assert!(refunded["credit_note"]["number"].is_string(), "{refunded}");
    let payments = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{bea}/payments"),
        None,
    )
    .await);
    assert_eq!(payments[0]["reversed_cents"], 9000);
    // si può tornare all'offerta di partenza: l'iscrizione trasferita non conta più
    let back = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/enrollments/{}/transfer", down["id"].as_str().unwrap()),
        Some(json!({"offer_id": offers[1]})),
    )
    .await;
    assert_eq!(back.status, 200, "{}", back.body);
}

#[laravel::test]
async fn sospensione_sposta_le_rate_e_riprende(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    ok(call(&ctx, &c, "PUT", "/api/installment-plans", Some(json!({"code": "nove", "name": "Nove rate",
        "lines": [{"share_bp": 10000, "due_rule": {"kind": "monthly", "day_of_month": 5, "count": 9}}]}))).await);
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "nuoto", "name": "Nuoto",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/prices"), Some(json!([{"code": "retta", "label": "Retta",
        "amount_cents": 9000, "revenue_nature": "specific_consideration", "installment_plan": "nove"}]))).await);
    let mut people = vec![];
    for name in ["Ada", "Bea"] {
        let p = person(&ctx, &c, name, "1990-01-01").await;
        let e = ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": p})),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        people.push((p, e));
    }
    let alive = |v: &Value| -> Vec<(String, i64)> {
        v[0]["installments"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["cancelled"] == false)
            .map(|r| {
                (
                    r["due_date"].as_str().unwrap().to_owned(),
                    r["amount_cents"].as_i64().unwrap(),
                )
            })
            .collect()
    };
    let path = |p: &str| format!("/api/persons/{p}/charges");
    let before = alive(&ok(call(&ctx, &c, "GET", &path(&people[0].0), None).await));
    let start: chrono::NaiveDate = before[2].0.parse().unwrap();
    // 45 giorni: dentro cadono sempre due scadenze mensili
    let end = start + chrono::Duration::days(45);

    // infortunio: rate spostate di 46 giorni dalla terza in poi
    let s = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/enrollments/{}/suspension", people[0].1),
        Some(json!({"starts_on": start, "ends_on": end, "reason": "Infortunio"})),
    )
    .await);
    assert_eq!(
        (s["effect"].clone(), s["installments"].clone()),
        (json!("shift"), json!(7))
    );
    let after = alive(&ok(call(&ctx, &c, "GET", &path(&people[0].0), None).await));
    assert_eq!(after.iter().map(|a| a.1).sum::<i64>(), 9000);
    assert_eq!(&after[..2], &before[..2]);
    let moved: chrono::NaiveDate = after[2].0.parse().unwrap();
    assert_eq!(moved, start + chrono::Duration::days(46));

    // un incasso registrato per errore e annullato non rende pagata la rata
    let bea_rates =
        ok(call(&ctx, &c, "GET", &path(&people[1].0), None).await)[0]["installments"].clone();
    let in_period = bea_rates
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["due_date"] == json!(start))
        .unwrap()["id"]
        .clone();
    let mistaken = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": people[1].0,
        "method": "cash", "amount_cents": 1000, "received_on": app::tenancy::today_offline(),
        "installment_ids": [in_period]})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/payments/{}/void", mistaken["id"].as_str().unwrap()),
        Some(json!({"reason": "Persona sbagliata"})),
    )
    .await);

    // riduzione: le rate del periodo si annullano con una rettifica
    let r = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/enrollments/{}/suspension", people[1].1),
        Some(json!({"starts_on": start, "ends_on": end, "reason": "Malattia", "effect": "reduce"})),
    )
    .await);
    assert_eq!(r["installments"], 2, "le rate che scadono nel periodo");
    let reduced = ok(call(&ctx, &c, "GET", &path(&people[1].0), None).await);
    assert_eq!(alive(&reduced).iter().map(|a| a.1).sum::<i64>(), 7000);
    assert_eq!(
        reduced[0]["list_amount_cents"].as_i64().unwrap()
            + reduced[0]["adjustments_cents"].as_i64().unwrap(),
        7000
    );

    // alla fine riprende da sola
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        EnrollmentSuspension::query()
            .update_values(values! {
                ends_on: db::raw!("(now() at time zone 'Europe/Rome')::date - 1"),
                starts_on: db::raw!("(now() at time zone 'Europe/Rome')::date - 30"),
            })
            .await
    })
    .await
    .unwrap();
    // il lavoro passa su tutti gli enti: altri test o dati rimasti possono contare in più
    assert!(app::actions::suspensions::resume_due().await.unwrap() >= 2);
    let list = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/offers/{offer}/enrollments"),
        None,
    )
    .await);
    assert!(
        list.as_array()
            .unwrap()
            .iter()
            .all(|e| e["status"] == "active")
    );
}

#[laravel::test]
async fn detrazione_sport_e_verifica_pubblica(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    // due entità: una con il registro sportivo, una senza
    let mut units = vec![];
    for (code, form, tax, regs) in [
        (
            "polisportiva",
            "asd",
            "01234567897",
            json!([{"registry": "sport_registry", "number": "RAS-1"}]),
        ),
        ("circolo", "aps", "07654321012", json!([])),
    ] {
        let entity = ok(call(&ctx, &c, "POST", "/api/legal-entities", Some(json!({"code": code, "name": code.to_uppercase(),
            "legal_form": form, "tax_code": tax, "fiscal_year_start_month": 1, "registrations": regs}))).await)["id"]
            .clone();
        units.push(
            ok(call(
                &ctx,
                &c,
                "POST",
                "/api/units",
                Some(json!({"code": format!("{code}-u"), "name": code,
            "legal_entity_id": entity, "active": true})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    let kind = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offer-types",
        Some(json!({"code": "corso-sport", "name": "Corso",
        "delivery": "group", "deduction_rule_code": "sport_i_quinquies"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kid = person(&ctx, &c, "Teo", "2015-03-01").await;
    let mom = person(&ctx, &c, "Mamma", "1985-03-01").await;
    let mut receipts = vec![];
    for (i, unit) in units.iter().enumerate() {
        let offer = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/offers",
            Some(json!({"code": format!("calcio-{i}"), "name": "Calcio",
            "offer_type_id": kind, "section_id": unit, "status": "published"})),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        ok(call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/offers/{offer}/prices"),
            Some(json!([{"code": "quota", "label": "Quota",
            "amount_cents": 15000, "revenue_nature": "specific_consideration", "deductible": true}])),
        )
        .await);
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": kid})),
        )
        .await);
        let charges = ok(call(
            &ctx,
            &c,
            "GET",
            &format!("/api/persons/{kid}/charges"),
            None,
        )
        .await);
        let rate = charges
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|x| x["installments"].as_array().unwrap().clone())
            .find(|r| r["paid_cents"] == 0)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned();
        let paid = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/payments",
            Some(json!({"payer_person_id": mom, "method": "bank_transfer",
            "amount_cents": 15000, "received_on": "2026-11-02", "installment_ids": [rate]})),
        )
        .await);
        receipts.push(paid["receipt"]["id"].as_str().unwrap().to_owned());
    }
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let data: Vec<Value> = tenancy::run(tenant, async || {
        let mut data = vec![];
        for receipt in &receipts {
            data.push(
                FiscalDocument::find_or_fail(receipt.parse::<uuid::Uuid>().unwrap())
                    .await?
                    .data
                    .expect("la ricevuta ha i dati"),
            );
        }
        Ok::<_, laravel::Error>(data)
    })
    .await
    .unwrap();
    let wording = data[0]["deductions"][0]["wording"]
        .as_str()
        .unwrap_or_default();
    assert!(
        wording.contains("Teo") && wording.contains("i-quinquies"),
        "{wording}"
    );
    assert_eq!(
        data[1]["deductions"],
        json!([]),
        "senza registro sportivo niente dicitura"
    );
    assert!(
        data[0]["document"]["qr_svg"]
            .as_str()
            .unwrap()
            .starts_with("<?xml")
            || data[0]["document"]["qr_svg"]
                .as_str()
                .unwrap()
                .contains("<svg")
    );

    // verifica pubblica, senza accesso: chi emette e quanto, niente dati delle persone
    let code = data[0]["document"]["verification_code"].as_str().unwrap();
    let public = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!("/api/public/documents/{code}"),
        None,
        None,
    )
    .await;
    assert_eq!(public.status, 200, "{}", public.body);
    assert_eq!(
        (
            public.body["kind"].clone(),
            public.body["total_cents"].clone(),
            public.body["issuer"].clone()
        ),
        (json!("receipt"), json!(15000), json!("POLISPORTIVA"))
    );
    assert!(!public.body.to_string().contains("Teo"));
    let missing = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/public/documents/NONESISTE",
        None,
        None,
    )
    .await;
    assert_eq!(missing.status, 404);

    // riepilogo per il 730 di chi paga: la ricevuta con detrazione, entro il tetto
    let summary_path = format!("/api/persons/{mom}/tax-summary?year=2026");
    let summary = ok(call(&ctx, &c, "GET", &summary_path, None).await);
    assert_eq!(summary.as_array().unwrap().len(), 1);
    assert_eq!(
        (
            summary[0]["beneficiary"].clone(),
            summary[0]["deductible_cents"].clone(),
            summary[0]["rule"].clone()
        ),
        (json!("Teo Grest"), json!(15000), json!("sport_i_quinquies"))
    );
    // uno storno parziale riduce il riepilogo, ma non oltre il resto della ricevuta
    let credit_note_path = format!("/api/fiscal-documents/{}/credit-note", receipts[0]);
    let partial = ok(call(
        &ctx,
        &c,
        "POST",
        &credit_note_path,
        Some(json!({"reason": "Una settimana non frequentata", "amount_cents": 5000})),
    )
    .await);
    assert!(partial["number"].as_str().unwrap().ends_with("/0001"));
    assert_eq!(
        ok(call(&ctx, &c, "GET", &summary_path, None).await)[0]["deductible_cents"],
        10000
    );
    let all = ok(call(&ctx, &c, "GET", "/api/fiscal/tax-summary?year=2026", None).await);
    assert_eq!(
        (all[0]["beneficiary"].clone(), all[0]["paid_cents"].clone()),
        (json!("Teo Grest"), json!(10000))
    );
    let file = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/fiscal/tax-summary/export?year=2026",
        Some(&c),
        None,
    )
    .await;
    assert_eq!(file.status, 200);
    let text = String::from_utf8_lossy(&file.raw);
    assert!(
        text.contains("Teo Grest") && text.contains("100,00"),
        "{text}"
    );
    let too_much = call(
        &ctx,
        &c,
        "POST",
        &credit_note_path,
        Some(json!({"reason": "Troppo", "amount_cents": 10001})),
    )
    .await;
    assert_eq!(too_much.body["error"]["code"], "payment.invalid");
    // lo storno del resto toglie la ricevuta dal riepilogo; un'altra nota sulla stessa ricevuta no
    let note = ok(call(
        &ctx,
        &c,
        "POST",
        &credit_note_path,
        Some(json!({"reason": "Ricevuta intestata al genitore sbagliato"})),
    )
    .await);
    assert!(note["number"].as_str().unwrap().ends_with("/0002"));
    let again = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/fiscal-documents/{}/credit-note", receipts[0]),
        Some(json!({"reason": "Di nuovo"})),
    )
    .await;
    assert_eq!(again.body["error"]["code"], "receipt.exists");
    assert_eq!(
        ok(call(&ctx, &c, "GET", &summary_path, None).await),
        json!([])
    );
}

/// Un corso col prezzo nelle scelte (voce del corso a 0 € detraibile, supplemento della formula a
/// 270 €, quota associativa non detraibile): la ricevuta del tutore ha la detrazione della formula,
/// anche nel riepilogo per il 730 e dopo una riemissione.
#[laravel::test]
async fn detrazione_dei_corsi_col_prezzo_nelle_scelte(app: laravel::Application) {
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
        Some(json!({"code": "asd", "name": "ASD",
        "legal_form": "asd", "tax_code": "01234567897", "fiscal_year_start_month": 1,
        "registrations": [{"registry": "sport_registry", "number": "RAS-1"}]})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let unit = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/units",
        Some(json!({"code": "asd-u", "name": "ASD",
        "legal_entity_id": entity, "active": true})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kind = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offer-types",
        Some(json!({"code": "corso-sport",
        "name": "Corso", "delivery": "group", "deduction_rule_code": "sport_i_quinquies"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "tromba", "name": "Tromba",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(json!([
        {"code": "corso", "label": "Corso", "amount_cents": 0,
         "revenue_nature": "specific_consideration", "deductible": true},
        {"code": "tessera", "label": "Quota associativa", "amount_cents": 500,
         "revenue_nature": "membership_fee"}])),
    )
    .await);
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/options"), Some(json!({"options": [
        {"code": "formula", "label": "Formula", "min_choices": 1, "max_choices": 1, "choices": [
            {"code": "ind30", "label": "Individuale 30 minuti e collettiva", "price_cents": 27000}]}]}))).await);
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/offers/{offer}"), None).await);
    let choice = detail["options"][0]["choices"][0]["id"].clone();
    let kid = person(&ctx, &c, "Teo", "2015-03-01").await;
    let mom = person(&ctx, &c, "Mamma", "1985-03-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/guardianships",
        Some(json!({"guardian_id": mom, "ward_id": kid,
        "kind": "parent", "can_view": true, "can_enroll": true, "can_pay": true,
        "receives_communications": true, "can_sign": true})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": kid, "choices": [choice]})),
    )
    .await);
    let rates: Vec<Value> = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{kid}/charges"),
        None,
    )
    .await)
    .as_array()
    .unwrap()
    .iter()
    .flat_map(|x| x["installments"].as_array().unwrap().clone())
    .map(|r| r["id"].clone())
    .collect();
    assert_eq!(rates.len(), 2, "formula e quota");
    let paid = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": mom,
        "method": "bank_transfer", "amount_cents": 27500, "received_on": "2026-11-02",
        "installment_ids": rates})),
    )
    .await);
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let deductions = |id: &str| {
        let id: uuid::Uuid = id.parse().unwrap();
        async move {
            tenancy::run(tenant, async || {
                Ok::<_, laravel::Error>(
                    FiscalDocument::find_or_fail(id).await?.data.expect("dati")["deductions"]
                        .clone(),
                )
            })
            .await
            .unwrap()
        }
    };
    let receipt = paid["receipt"]["id"].as_str().unwrap().to_owned();
    let found = deductions(&receipt).await;
    assert_eq!(
        (found.as_array().map(Vec::len), found[0]["amount"].clone()),
        (Some(1), json!(27000)),
        "{found}"
    );
    let summary_path = format!("/api/persons/{mom}/tax-summary?year=2026");
    let summary = ok(call(&ctx, &c, "GET", &summary_path, None).await);
    assert_eq!(
        (
            summary.as_array().unwrap().len(),
            summary[0]["paid_cents"].clone()
        ),
        (1, json!(27000)),
        "{summary}"
    );

    let new = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/fiscal-documents/{receipt}/reissues"),
        Some(json!({"reason": "Ricalcolo"})),
    )
    .await);
    assert_eq!(
        deductions(new["id"].as_str().unwrap()).await[0]["amount"],
        27000
    );
    let summary = ok(call(&ctx, &c, "GET", &summary_path, None).await);
    assert_eq!(
        (
            summary.as_array().unwrap().len(),
            summary[0]["receipts"].clone()
        ),
        (1, json!([new["number"].clone()]))
    );
}

#[laravel::test]
async fn detrazione_per_voce_e_ricevuta_riemessa(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    // l'entità nasce senza registro sportivo: la ricevuta esce senza detrazione
    let mut body = json!({"code": "asd", "name": "ASD", "legal_form": "asd", "tax_code": "01234567897",
                          "fiscal_year_start_month": 1, "registrations": []});
    let entity = ok(call(&ctx, &c, "POST", "/api/legal-entities", Some(body.clone())).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let unit = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/units",
        Some(json!({"code": "asd-u", "name": "ASD",
        "legal_entity_id": entity, "active": true})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kind = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offer-types",
        Some(json!({"code": "corso-sport",
        "name": "Corso", "delivery": "group", "deduction_rule_code": "sport_i_quinquies"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "nuoto", "name": "Nuoto",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // il corso è detraibile, la quota associativa no
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(json!([
        {"code": "corso", "label": "Corso", "amount_cents": 15000,
         "revenue_nature": "specific_consideration", "deductible": true},
        {"code": "tessera", "label": "Quota associativa", "amount_cents": 1000,
         "revenue_nature": "membership_fee"}])),
    )
    .await);
    let prices = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/offers/{offer}/prices"),
        None,
    )
    .await);
    assert_eq!(
        prices
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["deductible"].clone())
            .collect::<Vec<_>>(),
        [json!(true), json!(false)]
    );
    let kid = person(&ctx, &c, "Teo", "2015-03-01").await;
    let mom = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Mamma",
        "last_name": "Grest", "birth_date": "1985-03-01", "email": "mamma.grest@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": kid})),
    )
    .await);
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{kid}/charges"),
        None,
    )
    .await);
    let rates: Vec<Value> = charges
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|x| x["installments"].as_array().unwrap().clone())
        .map(|r| r["id"].clone())
        .collect();
    assert_eq!(rates.len(), 2);
    let paid = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": mom,
        "method": "bank_transfer", "amount_cents": 16000, "received_on": "2026-11-02",
        "installment_ids": rates})),
    )
    .await);
    let old = paid["receipt"]["id"].as_str().unwrap().to_owned();
    let old_number = paid["receipt"]["number"].as_str().unwrap().to_owned();
    let summary_path = format!("/api/persons/{mom}/tax-summary?year=2026");
    assert_eq!(
        ok(call(&ctx, &c, "GET", &summary_path, None).await),
        json!([])
    );

    // col registro la nuova ricevuta ha la detrazione, ma solo del corso
    body["registrations"] = json!([{"registry": "sport_registry", "number": "RAS-1"}]);
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/legal-entities/{entity}"),
        Some(body),
    )
    .await);
    let reissue_path = format!("/api/fiscal-documents/{old}/reissues");
    let new = ok(call(
        &ctx,
        &c,
        "POST",
        &reissue_path,
        Some(json!({"reason": "Ricalcolo della detrazione"})),
    )
    .await);
    assert_ne!(new["number"], json!(old_number));
    let summary = ok(call(&ctx, &c, "GET", &summary_path, None).await);
    assert_eq!(
        (
            summary.as_array().unwrap().len(),
            summary[0]["paid_cents"].clone(),
            summary[0]["receipts"].clone()
        ),
        (1, json!(15000), json!([new["number"].clone()]))
    );
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let (data, notes): (Value, u64) = tenancy::run(tenant, async || {
        let data = FiscalDocument::find_or_fail(
            new["id"].as_str().unwrap().parse::<uuid::Uuid>().unwrap(),
        )
        .await?
        .data
        .expect("la ricevuta ha i dati");
        let notes = FiscalDocument::query()
            .filter(FiscalDocument::related_document_id.eq(uuid::Uuid::parse_str(&old).unwrap()))
            .filter(FiscalDocument::kind.eq("credit_note"))
            .count()
            .await?;
        Ok::<_, laravel::Error>((data, notes))
    })
    .await
    .unwrap();
    assert_eq!(notes, 1, "la vecchia ricevuta è stornata per intero");
    assert_eq!(data["receipt"]["replaces"], json!(old_number));
    assert_eq!(
        data["receipt"]["items"].as_array().unwrap().len(),
        2,
        "tutte le voci restano"
    );
    assert_eq!(data["deductions"][0]["amount"], 15000);

    // l'incasso mostra la ricevuta nuova; la vecchia non si riemette due volte
    let payments = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{kid}/payments"),
        None,
    )
    .await);
    assert_eq!(payments.as_array().unwrap().len(), 1);
    assert_eq!(payments[0]["receipt_number"], new["number"]);
    let again = call(
        &ctx,
        &c,
        "POST",
        &reissue_path,
        Some(json!({"reason": "Di nuovo"})),
    )
    .await;
    assert_eq!(again.body["error"]["code"], "payment.invalid");

    // il riepilogo per il 730 in PDF: dalla scheda, o chiesto dall'area riservata
    let issued = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{mom}/tax-summary/document"),
        Some(json!({"year": 2026})),
    )
    .await)["id"]
        .clone();
    let empty = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{mom}/tax-summary/document"),
        Some(json!({"year": 2024})),
    )
    .await;
    assert_eq!(
        empty.body["error"]["code"], "request.invalid",
        "niente da riepilogare"
    );
    let tax: Value = tenancy::run(tenant, async || {
        let issued =
            IssuedDocument::find_or_fail(issued.as_str().unwrap().parse::<uuid::Uuid>().unwrap())
                .await?;
        Ok::<_, laravel::Error>(issued.data["tax"].clone())
    })
    .await
    .unwrap();
    assert_eq!(
        (tax["total"].clone(), tax["rows"][0]["beneficiary"].clone()),
        (json!(15000), json!("Teo Grest"))
    );
    let m = crate::portal::account_for(&ctx, &c, &mom, "mamma.grest@example.org").await;
    let none = call(
        &ctx,
        &m,
        "POST",
        "/api/portal/document-requests",
        Some(json!({"kind": "tax_summary", "year": 2024})),
    )
    .await;
    assert_eq!(none.body["error"]["code"], "request.invalid");
    let asked = ok(call(
        &ctx,
        &m,
        "POST",
        "/api/portal/document-requests",
        Some(json!({"kind": "tax_summary", "year": 2026, "purpose": "per la banca"})),
    )
    .await)["id"]
        .clone();
    // la stessa richiesta ancora in attesa non si ripete; per chi non è in famiglia non si chiede
    let twice = call(
        &ctx,
        &m,
        "POST",
        "/api/portal/document-requests",
        Some(json!({"kind": "tax_summary", "year": 2026})),
    )
    .await;
    assert_eq!(
        twice.body["error"]["code"], "request.invalid",
        "{}",
        twice.body
    );
    let stranger = call(
        &ctx,
        &m,
        "POST",
        "/api/portal/document-requests",
        Some(json!({"kind": "tax_summary", "year": 2026, "person_id": kid})),
    )
    .await;
    assert_eq!(stranger.status, 404);
    let pending = ok(call(&ctx, &m, "GET", "/api/portal/document-requests", None).await);
    let mine_pending = pending["requests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == asked)
        .unwrap();
    assert_eq!(
        mine_pending["purpose"],
        Value::Null,
        "a cosa serve vale solo per l'attestato"
    );
    assert!(
        pending["people"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == json!(mom))
    );
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!(
            "/api/document-requests/{}/decision",
            asked.as_str().unwrap()
        ),
        Some(json!({"approve": true})),
    )
    .await);
    let mine = ok(call(&ctx, &m, "GET", "/api/portal/document-requests", None).await);
    let r = mine["requests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["id"] == asked)
        .unwrap();
    assert_eq!(
        (r["kind"].clone(), r["year"].clone(), r["status"].clone()),
        (json!("tax_summary"), json!(2026), json!("approved"))
    );
    assert!(r["issued_document_id"].is_string());
}

#[laravel::test]
async fn riepilogo_dell_iscrizione_e_addebito_a_mano(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let how = "Bonifico su IT60X0542811101000000123456, causale: nome e corso.";
    let entity = ok(call(&ctx, &c, "POST", "/api/legal-entities", Some(json!({"code": "banda",
        "name": "Banda", "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1,
        "payment_instructions": format!("  {how}  ")}))).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let unit = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/units",
        Some(json!({"code": "scuola", "name": "Scuola",
        "legal_entity_id": entity, "active": true})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let kind = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offer-types",
        Some(json!({"code": "corso",
        "name": "Corso", "delivery": "group"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "chitarra",
        "name": "Chitarra", "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/prices"), Some(json!([
        {"code": "corso", "label": "Corso", "amount_cents": 123456, "revenue_nature": "specific_consideration"},
        {"code": "tessera", "label": "Quota associativa", "amount_cents": 500, "revenue_nature": "membership_fee"}]))).await);
    // un minore con la mamma che paga: il riepilogo va a lei, non a lui
    let kid = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Teo", "last_name": "Neri",
        "birth_date": "2015-03-01", "email": "teo.neri@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mom = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Sara", "last_name": "Neri",
        "birth_date": "1985-03-01", "email": "sara.neri@example.org"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/guardianships",
        Some(json!({"guardian_id": mom, "ward_id": kid,
        "kind": "parent", "can_view": true, "can_enroll": true, "can_pay": true,
        "receives_communications": true, "can_sign": true})),
    )
    .await);
    let first = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": kid})),
    )
    .await);
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let summaries = || async {
        tenancy::run(tenant, async || {
            Ok::<_, laravel::Error>(
                Message::query()
                    .filter(Message::template.eq("enrollment-summary"))
                    .order_by(Message::queued_at)
                    .get()
                    .await?
                    .into_iter()
                    .map(|m| (m.recipient, m.payload))
                    .collect::<Vec<(String, Value)>>(),
            )
        })
        .await
        .unwrap()
    };
    let sent = summaries().await;
    assert_eq!(sent.len(), 1, "{sent:?} {first}");
    let (to, payload) = &sent[0];
    assert_eq!(to, "sara.neri@example.org");
    assert_eq!(payload["person"], "Teo Neri");
    assert_eq!(payload["offer"], "Chitarra");
    assert_eq!(payload["total"], "1.239,56 €");
    assert_eq!(payload["how"], how);
    let list = payload["list"].as_str().unwrap();
    assert!(
        list.contains("- Corso: 1.234,56 € entro il ")
            && list.contains("- Quota associativa: 5,00 €"),
        "{list}"
    );

    // l'addebito a mano: una rata sola, poi si incassa con la ricevuta
    let bad = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{kid}/charges"),
        Some(json!({"legal_entity_id": entity,
        "description": "Libro", "amount_cents": 1500})),
    )
    .await;
    assert_eq!(
        bad.body["error"]["code"], "payment.invalid",
        "serve la natura"
    );
    let charge = ok(call(&ctx, &c, "POST", &format!("/api/persons/{kid}/charges"), Some(json!({"legal_entity_id": entity,
        "description": "Metodo per chitarra", "amount_cents": 1500, "revenue_nature": "specific_consideration",
        "due_on": "2026-11-30"}))).await)["id"]
        .clone();
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{kid}/charges"),
        None,
    )
    .await);
    let book = charges
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == charge)
        .unwrap();
    assert_eq!(book["description"], "Metodo per chitarra");
    let rate = &book["installments"][0];
    assert_eq!(
        (rate["due_date"].clone(), rate["amount_cents"].clone()),
        (json!("2026-11-30"), json!(1500))
    );
    let paid = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": mom, "method": "cash",
        "amount_cents": 1500, "received_on": "2026-11-07", "installment_ids": [rate["id"]]})),
    )
    .await);
    assert!(paid["receipt"]["number"].is_string(), "{paid}");
    assert_eq!(
        summaries().await.len(),
        1,
        "l'addebito a mano non manda il riepilogo"
    );
}

#[laravel::test]
async fn pagamento_online_webhook_ripetuti_e_fuori_ordine(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "yoga", "name": "Yoga",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(json!([{"code": "quota", "label": "Quota",
        "amount_cents": 6000, "revenue_nature": "specific_consideration"}])),
    )
    .await);
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": ada})),
    )
    .await);
    let charges_path = format!("/api/persons/{ada}/charges");
    let rate = ok(call(&ctx, &c, "GET", &charges_path, None).await)[0]["installments"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let start =
        || json!({"payer_person_id": ada, "installment_ids": [rate], "provider": "card_test"});

    let abandoned = ok(call(&ctx, &c, "POST", "/api/payments/online", Some(start())).await);
    // il pagamento lasciato a metà lascia il posto al nuovo (un suo esito in ritardo vale lo stesso)
    let first = ok(call(&ctx, &c, "POST", "/api/payments/online", Some(start())).await);
    assert_eq!(first["amount_cents"], 6000);
    assert_ne!(first["provider_ref"], abandoned["provider_ref"]);

    // gli id degli eventi del provider sono unici per sempre: qui unici anche fra un giro di test e l'altro
    let run = uuid::Uuid::new_v4().simple().to_string();
    let event = |id: &str, reference: &Value, kind: &str, at: &str| {
        let body = json!({"event_id": format!("{id}_{run}"), "provider_ref": reference, "type": kind, "fee_cents": 180, "created_at": at});
        let ctx = &ctx;
        async move {
            send(
                &ctx.app,
                "POST",
                &ctx.a,
                "/api/webhooks/fake",
                None,
                Some(body),
            )
            .await
        }
    };
    let ok_event = event(
        "evt_1",
        &first["provider_ref"],
        "payment.succeeded",
        "2026-11-02T10:00:00Z",
    )
    .await;
    assert_eq!(ok_event.body["result"], "applied", "{}", ok_event.body);
    assert_eq!(
        event(
            "evt_1",
            &first["provider_ref"],
            "payment.succeeded",
            "2026-11-02T10:00:00Z"
        )
        .await
        .body["result"],
        "duplicate"
    );
    // un fallimento più vecchio arrivato dopo: l'incasso concluso non cambia
    assert_eq!(
        event(
            "evt_0",
            &first["provider_ref"],
            "payment.failed",
            "2026-11-02T09:59:00Z"
        )
        .await
        .body["result"],
        "ignored"
    );
    assert_eq!(
        event(
            "evt_2",
            &first["provider_ref"],
            "payment.succeeded",
            "2026-11-02T10:01:00Z"
        )
        .await
        .body["result"],
        "ignored"
    );

    let payments = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ada}/payments"),
        None,
    )
    .await);
    let done: Vec<&Value> = payments
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["status"] == "succeeded")
        .collect();
    assert_eq!(done.len(), 1, "un solo incasso");
    assert!(done[0]["receipt_number"].is_string(), "con la sua ricevuta");
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let fee = tenancy::run(tenant, async || {
        Ok::<_, laravel::Error>(
            Payment::query()
                .filter(Payment::status.eq("succeeded"))
                .first_or_fail()
                .await?
                .fee_cents,
        )
    })
    .await
    .unwrap();
    assert_eq!(fee, 180, "commissioni registrate a parte");
    let paid =
        ok(call(&ctx, &c, "GET", &charges_path, None).await)[0]["installments"][0]["paid_cents"]
            .clone();
    assert_eq!(paid, 6000);

    // un pagamento fallito libera la rata
    let bea = person(&ctx, &c, "Bea", "1990-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": bea})),
    )
    .await);
    let bea_rate = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{bea}/charges"),
        None,
    )
    .await)[0]["installments"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let try_pay =
        || json!({"payer_person_id": bea, "installment_ids": [bea_rate], "provider": "card_test"});
    let attempt = ok(call(&ctx, &c, "POST", "/api/payments/online", Some(try_pay())).await);
    assert_eq!(
        event(
            "evt_9",
            &attempt["provider_ref"],
            "payment.failed",
            "2026-11-02T11:00:00Z"
        )
        .await
        .body["result"],
        "applied"
    );
    let stale = ok(call(&ctx, &c, "POST", "/api/payments/online", Some(try_pay())).await);

    // una sessione mai conclusa scade e la rata torna pagabile; l'esito tardivo (SEPA, webhook
    // fermo) registra l'incasso, senza la rata che intanto un altro pagamento tiene
    tenancy::run(tenant, async || {
        Payment::query()
            .filter(Payment::provider_ref.eq(stale["provider_ref"].as_str().unwrap()))
            .update_values(values! { created_at: db::raw!("now() - interval '26 hours'") })
            .await
    })
    .await
    .unwrap();
    assert!(app::actions::providers::expire_sessions().await.unwrap() >= 1);
    // `auto` prende il primo metodo pronto dell'entità: senza Stripe né PayPal, la carta di prova
    let again = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments/online",
        Some(json!({"payer_person_id": bea, "installment_ids": [bea_rate], "provider": "auto"})),
    )
    .await);
    assert!(again["provider_ref"].as_str().unwrap().starts_with("fake_"));
    assert_eq!(
        event(
            "evt_10",
            &stale["provider_ref"],
            "payment.succeeded",
            "2026-11-03T11:00:00Z"
        )
        .await
        .body["result"],
        "applied"
    );
    let (status, allocated): (String, i64) = tenancy::run(tenant, async || {
        sql::query(
            "select p.status, (select count(*) from payment_allocation a where a.payment_id = p.id)
             from payment p where p.provider_ref = $1",
        )
        .bind(stale["provider_ref"].as_str().unwrap())
        .one()
        .await
    })
    .await
    .unwrap();
    assert_eq!((status.as_str(), allocated), ("succeeded", 0));
}

#[laravel::test]
async fn estratto_conto_abbinato_agli_incassi(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "pilates", "name": "Pilates",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(json!([{"code": "quota", "label": "Quota",
        "amount_cents": 4500, "revenue_nature": "specific_consideration"}])),
    )
    .await);
    let mut people = vec![];
    for (first, last) in [
        ("Ada", "Bianchi"),
        ("Bea", "Verdi"),
        ("Cia", "Rossi"),
        ("Dino", "Rossi"),
    ] {
        let p = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/persons",
            Some(json!({"first_name": first, "last_name": last,
            "birth_date": "1990-01-01"})),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": p})),
        )
        .await);
        let rate = ok(call(&ctx, &c, "GET", &format!("/api/persons/{p}/charges"), None).await)[0]["installments"][0]["id"]
            .as_str().unwrap().to_owned();
        people.push((p, rate));
    }
    // Bianchi ha già un bonifico registrato a mano
    let manual = ok(call(&ctx, &c, "POST", "/api/payments", Some(json!({"payer_person_id": people[0].0,
        "method": "bank_transfer", "amount_cents": 4500, "received_on": "2026-11-02", "installment_ids": [people[0].1]}))).await);

    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let entity = crate::common::section_entity(tenant, &unit).await;
    let bank_account = |name: &'static str| {
        let (ctx, c) = (&ctx, &c);
        async move {
            ok(call(
                ctx,
                c,
                "POST",
                "/api/cash-accounts",
                Some(json!({"legal_entity_id": entity, "kind": "bank",
                "name": name, "methods": ["bank_transfer"]})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let (bank, other_bank) = (bank_account("Banca").await, bank_account("Posta").await);
    let csv = "Data;Importo;Descrizione;Controparte\n03/11/2026;45,00;Bonifico quota pilates Bianchi;BIANCHI ADA\n\
               04/11/2026;45,00;Quota corso Verdi Bea;VERDI BEA\n05/11/2026;-12,50;Commissioni bancarie;\n\
               06/11/2026;90,00;Quote figli famiglia Rossi;ROSSI MARIO\n";
    let import = |ctx: &Ctx, c: &str, account: &str| {
        let path = format!("/api/bank/imports?cash_account_id={account}");
        let (app, slug, c) = (ctx.app.clone(), ctx.a.clone(), c.to_owned());
        async move {
            crate::common::send_raw(
                &app,
                "POST",
                &slug,
                &path,
                Some(&c),
                csv.as_bytes().to_vec(),
            )
            .await
        }
    };
    let first = import(&ctx, &c, &bank).await;
    assert_eq!(first.status, 200, "{}", first.body);
    assert_eq!(
        (
            first.body["imported"].clone(),
            first.body["matched"].clone()
        ),
        (json!(4), json!(1))
    );
    let again = import(&ctx, &c, &bank).await;
    assert_eq!(
        (
            again.body["imported"].clone(),
            again.body["duplicates"].clone()
        ),
        (json!(0), json!(4))
    );
    // lo stesso estratto su un altro conto: righe nuove, e il bonifico di Bianchi è già sul primo
    let elsewhere = import(&ctx, &c, &other_bank).await;
    assert_eq!(
        (
            elsewhere.body["imported"].clone(),
            elsewhere.body["matched"].clone()
        ),
        (json!(4), json!(0))
    );

    let list = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/bank/transactions?cash_account_id={bank}"),
        None,
    )
    .await)["items"]
        .clone();
    let row = |text: &str| {
        list.as_array()
            .unwrap()
            .iter()
            .find(|t| t["description"].as_str().unwrap().contains(text))
            .unwrap()
            .clone()
    };
    assert_eq!(
        row("Bianchi")["payment_id"],
        manual["id"],
        "abbinato all'incasso giusto"
    );
    let verdi = row("Verdi");
    assert_eq!(
        verdi["suggestions"][0]["installment_id"],
        json!(people[1].1)
    );
    assert!(
        row("Commissioni")["suggestions"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let matched = ok(call(
        &ctx,
        &c,
        "POST",
        &format!(
            "/api/bank/transactions/{}/match",
            verdi["id"].as_str().unwrap()
        ),
        Some(json!({"installment_ids": [people[1].1], "payer_person_id": people[1].0})),
    )
    .await);
    assert!(matched["receipt"]["number"].is_string());
    let paid = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{}/charges", people[1].0),
        None,
    )
    .await)[0]["installments"][0]["paid_cents"]
        .clone();
    assert_eq!(paid, 4500);

    // un bonifico solo per due rate di due persone: nessuna rata da sola, le due insieme sì
    let rossi = row("Rossi");
    assert!(rossi["suggestions"].as_array().unwrap().is_empty());
    let mut together: Vec<String> = rossi["combined"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["installment_id"].as_str().unwrap().to_owned())
        .collect();
    together.sort();
    let mut expected = vec![people[2].1.clone(), people[3].1.clone()];
    expected.sort();
    assert_eq!(together, expected);
    let matched = ok(call(
        &ctx,
        &c,
        "POST",
        &format!(
            "/api/bank/transactions/{}/match",
            rossi["id"].as_str().unwrap()
        ),
        Some(json!({"installment_ids": together, "payer_person_id": rossi["combined"][0]["payer_person_id"]})),
    )
    .await);
    assert!(matched["receipt"]["number"].is_string());
    for (p, _) in &people[2..] {
        let paid = ok(call(&ctx, &c, "GET", &format!("/api/persons/{p}/charges"), None).await)[0]
            ["installments"][0]["paid_cents"]
            .clone();
        assert_eq!(paid, 4500);
    }
}

#[laravel::test]
async fn chiusura_di_cassa_per_operatore(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "zumba", "name": "Zumba",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(json!([{"code": "quota", "label": "Quota",
        "amount_cents": 3000, "revenue_nature": "specific_consideration"}])),
    )
    .await);
    for (name, method) in [("Ada", "cash"), ("Bea", "cash"), ("Cio", "bank_transfer")] {
        let p = person(&ctx, &c, name, "1990-01-01").await;
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": p})),
        )
        .await);
        let rate = ok(call(&ctx, &c, "GET", &format!("/api/persons/{p}/charges"), None).await)[0]["installments"][0]["id"]
            .as_str().unwrap().to_owned();
        ok(call(
            &ctx,
            &c,
            "POST",
            "/api/payments",
            Some(json!({"payer_person_id": p, "method": method,
            "amount_cents": 3000, "received_on": "2026-11-02", "installment_ids": [rate]})),
        )
        .await);
    }
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let entity = crate::common::section_entity(tenant, &unit).await;

    let open = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/cash/open?legal_entity_id={entity}"),
        None,
    )
    .await);
    assert_eq!(
        (
            open["payments"].as_array().unwrap().len(),
            open["expected_cents"].clone()
        ),
        (2, json!(6000)),
        "solo i contanti"
    );
    let first = open["payments"][0]["payer_name"].as_str().unwrap();
    assert!(first.starts_with("Bea"), "prima l'ultimo incasso: {first}");
    let short = json!({"legal_entity_id": entity, "counted_cents": 5500});
    let refused = call(&ctx, &c, "POST", "/api/cash/closings", Some(short)).await;
    assert_eq!(
        refused.body["error"]["code"], "payment.invalid",
        "una differenza vuole la nota"
    );
    let closed = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cash/closings",
        Some(
            json!({"legal_entity_id": entity, "counted_cents": 5500, "note": "Resto dato in più"}),
        ),
    )
    .await);
    assert_eq!(
        (
            closed["difference_cents"].clone(),
            closed["payments"].clone()
        ),
        (json!(-500), json!(2))
    );
    let open = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/cash/open?legal_entity_id={entity}"),
        None,
    )
    .await);
    assert_eq!(open["expected_cents"], 0, "già chiusi");

    // un rimborso in contanti esce dalla stessa cassa: la chiusura lo toglie dall'atteso
    let dea = person(&ctx, &c, "Dea", "1990-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": dea})),
    )
    .await);
    let rate = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{dea}/charges"),
        None,
    )
    .await)[0]["installments"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let paid = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": dea, "method": "cash",
        "amount_cents": 3000, "received_on": "2026-11-03", "installment_ids": [rate]})),
    )
    .await);
    tenancy::run(tenant, async || {
        // la rata annullata lascia libero l'incasso, che si rimborsa in parte dalla cassa
        sql::query("delete from payment_allocation where payment_id = $1::uuid")
            .bind(paid["id"].as_str().unwrap())
            .exec()
            .await?;
        let anna = Account::query()
            .filter(Account::email.eq("anna@example.org"))
            .first_or_fail()
            .await?;
        create!(Refund {
            payment_id: paid["id"].as_str().unwrap().parse::<uuid::Uuid>().unwrap(),
            amount_cents: 1000,
            refunded_on: app::support::time::from_naive(chrono::Utc::now().date_naive()),
            reason: "Ritiro",
            method: "cash",
            created_by_account_id: anna.id,
        })
        .await?;
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
    let open = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/cash/open?legal_entity_id={entity}"),
        None,
    )
    .await);
    assert_eq!(
        (
            open["expected_cents"].clone(),
            open["refunds_cents"].clone()
        ),
        (json!(2000), json!(1000))
    );
    let closed = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/cash/closings",
        Some(json!({"legal_entity_id": entity, "counted_cents": 2000})),
    )
    .await);
    assert_eq!(closed["difference_cents"], 0, "{closed}");
    let open = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/cash/open?legal_entity_id={entity}"),
        None,
    )
    .await);
    assert_eq!(open["refunds_cents"], 0, "il rimborso è nella chiusura");
    let history = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/cash/closings?legal_entity_id={entity}"),
        None,
    )
    .await);
    assert_eq!(
        history["items"].as_array().unwrap().len(),
        2,
        "due chiusure"
    );
}

#[laravel::test]
async fn bollo_sulle_ricevute_oltre_la_soglia(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let virtual_without_text = call(
        &ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(
            json!({"code": "srl", "name": "SSD Srl", "legal_form": "aps", "tax_code": "07654321012",
        "fiscal_year_start_month": 1, "stamp_duty": "virtual"}),
        ),
    )
    .await;
    assert_eq!(virtual_without_text.status, 400);

    let (unit, kind) = structure(&ctx, &c).await;
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let entity = crate::common::section_entity(tenant, &unit).await;
    tenancy::run(tenant, async || {
        LegalEntity::query()
            .filter(LegalEntity::id.eq(entity))
            .update_values(values! {
                stamp_duty: "virtual",
                stamp_duty_text: "Imposta di bollo assolta in modo virtuale, aut. n. 1 del 2026",
            })
            .await
    })
    .await
    .unwrap();
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "danza", "name": "Danza",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(json!([{"code": "retta", "label": "Retta",
        "amount_cents": 20000, "revenue_nature": "specific_consideration"}])),
    )
    .await);
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": ada})),
    )
    .await);
    let rate = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ada}/charges"),
        None,
    )
    .await)[0]["installments"][0]["id"]
        .clone();
    let pay = |amount: i64| {
        json!({"payer_person_id": ada, "method": "cash", "amount_cents": amount,
        "received_on": "2026-11-02", "installment_ids": [rate]})
    };
    // sotto la soglia niente bollo, sopra la dicitura dell'entità
    let small = ok(call(&ctx, &c, "POST", "/api/payments", Some(pay(7747))).await);
    let large = ok(call(&ctx, &c, "POST", "/api/payments", Some(pay(10000))).await);
    let stamp = |payment: &Value| {
        let payment = payment["id"]
            .as_str()
            .unwrap()
            .parse::<uuid::Uuid>()
            .unwrap();
        tenancy::run(tenant, async move || {
            let document = FiscalDocument::query()
                .filter(FiscalDocument::payment_id.eq(payment))
                .first_or_fail()
                .await?;
            Ok::<_, laravel::Error>(document.data.unwrap_or_default()["stamp_duty"].clone())
        })
    };
    let none: Value = stamp(&small).await.unwrap();
    let due: Value = stamp(&large).await.unwrap();
    assert_eq!(none, Value::Null);
    assert_eq!(
        (due["mode"].clone(), due["amount"].clone()),
        (json!("virtual"), json!(200))
    );
    assert!(due["wording"].as_str().unwrap().contains("aut. n. 1"));
}

#[laravel::test]
async fn fattura_elettronica_in_xml(app: laravel::Application) {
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
        Some(json!({"code": "ssd", "name": "SSD Nuoto & Co", "legal_form": "ssd", "tax_code": "07654321012",
        "vat_number": "07654321012", "address": "Via Roma 1, 37060 Sona (VR)", "fiscal_year_start_month": 1})),
    )
    .await)["id"]
        .clone();
    let org = |address: &str| {
        json!({"name": "Bar Sport srl", "vat_number": "01234567897", "sdi_code": "abc1234",
               "address": address})
    };
    let bar = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(org("Piazza Bra 10, 37121 Verona (VR)")),
    )
    .await)["id"]
        .clone();
    let lines = json!([
        {"description": "Sponsorizzazione maglie", "unit_cents": 50000, "vat_rate": 22},
        {"description": "Corso aziendale", "quantity": 2, "unit_cents": 10000, "vat_rate": 0, "vat_nature": "N4"}
    ]);
    let bad = call(
        &ctx,
        &c,
        "POST",
        "/api/invoices",
        Some(json!({"legal_entity_id": entity, "party_id": bar,
        "lines": [{"description": "x", "unit_cents": 100, "vat_rate": 0}]})),
    )
    .await;
    assert_eq!(
        bad.body["error"]["code"], "invoice.invalid",
        "a zero serve la natura"
    );
    let invoice = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/invoices",
        Some(json!({"legal_entity_id": entity,
        "party_id": bar, "issued_on": "2026-11-02", "lines": lines})),
    )
    .await);
    assert_eq!(invoice["number"], "2026/0001");
    assert_eq!(invoice["total_cents"], 50000 + 11000 + 20000);
    // la 0002 non può portare una data prima della 0001
    let earlier = call(
        &ctx,
        &c,
        "POST",
        "/api/invoices",
        Some(json!({"legal_entity_id": entity,
        "party_id": bar, "issued_on": "2026-11-01", "lines": lines})),
    )
    .await;
    assert_eq!(
        earlier.body["error"]["code"], "invoice.invalid",
        "{}",
        earlier.body
    );
    // il numero preso prima del controllo sulla data torna libero: la fattura rifiutata non lascia buchi
    let next = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/invoices",
        Some(json!({"legal_entity_id": entity,
        "party_id": bar, "issued_on": "2026-11-02", "lines": lines})),
    )
    .await);
    assert_eq!(next["number"], "2026/0002");

    let xml = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!("/api/invoices/{}/xml", invoice["id"].as_str().unwrap()),
        Some(&c),
        None,
    )
    .await;
    let text = String::from_utf8(xml.raw.clone()).unwrap();
    for piece in [
        "<FormatoTrasmissione>FPR12</FormatoTrasmissione>",
        "<CodiceDestinatario>ABC1234</CodiceDestinatario>",
        "<Denominazione>SSD Nuoto &amp; Co</Denominazione>",
        "<CAP>37121</CAP><Comune>Verona</Comune><Provincia>VR</Provincia>",
        "<ImponibileImporto>500.00</ImponibileImporto><Imposta>110.00</Imposta>",
        "<Natura>N4</Natura><ImponibileImporto>200.00</ImponibileImporto>",
        "<ImportoTotaleDocumento>810.00</ImportoTotaleDocumento>",
    ] {
        assert!(text.contains(piece), "{piece} in {text}");
    }
}

#[laravel::test]
async fn sede_dell_organizzazione_come_la_legge_la_fattura(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let org = |address: &str| json!({"name": "Bar Sport srl", "address": address});
    let bad = call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(org("Via Roma 1, Sona")),
    )
    .await;
    assert_eq!(bad.status, 400);
    assert_eq!(
        bad.body["error"]["fields"]["address"],
        "organization.address_format"
    );
    let id = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(org("Via Roma 1, 37060 Sona (VR)")),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // una sede scritta prima in un'altra forma non blocca le altre modifiche, una nuova sì
    let tenant = ctx.tenant(&ctx.a).await;
    let uuid: uuid::Uuid = id.parse().unwrap();
    tenancy::run(tenant, async || {
        sql::query("update organization set address = 'Sede vecchia' where id = $1")
            .bind(uuid)
            .exec()
            .await
    })
    .await
    .unwrap();
    let path = format!("/api/organizations/{id}");
    let same = json!({"name": "Bar Sport", "phone": "045 123456", "address": "Sede vecchia"});
    assert!(
        call(&ctx, &c, "PUT", &path, Some(same))
            .await
            .status
            .is_success()
    );
    let changed = call(&ctx, &c, "PUT", &path, Some(org("Altra sede"))).await;
    assert_eq!(changed.body["error"]["code"], "organization.address_format");
    assert!(
        call(
            &ctx,
            &c,
            "PUT",
            &path,
            Some(org("Piazza Bra 10 37121 Verona"))
        )
        .await
        .status
        .is_success()
    );
}

#[laravel::test]
async fn annullo_di_un_incasso(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "tennis", "name": "Tennis",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(json!([{"code": "quota", "label": "Quota",
        "amount_cents": 3000, "revenue_nature": "specific_consideration"}])),
    )
    .await);
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": ada})),
    )
    .await);
    let charges_path = format!("/api/persons/{ada}/charges");
    let rate =
        ok(call(&ctx, &c, "GET", &charges_path, None).await)[0]["installments"][0]["id"].clone();
    let paid = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": ada, "method": "cash",
        "amount_cents": 3000, "received_on": "2026-11-02", "installment_ids": [rate]})),
    )
    .await);
    let void_path = format!("/api/payments/{}/void", paid["id"].as_str().unwrap());

    let no_reason = call(&ctx, &c, "POST", &void_path, Some(json!({"reason": " "}))).await;
    assert_eq!(no_reason.body["error"]["code"], "payment.invalid");
    let voided = ok(call(
        &ctx,
        &c,
        "POST",
        &void_path,
        Some(json!({"reason": "Registrato sulla persona sbagliata"})),
    )
    .await);
    assert!(
        voided["credit_note"]["number"].is_string(),
        "la ricevuta si storna"
    );
    assert!(voided["warning"].is_string(), "annulla chi ha registrato");
    // le rate tornano da pagare; l'incasso resta, annullato e col motivo
    let left =
        ok(call(&ctx, &c, "GET", &charges_path, None).await)[0]["installments"][0]["paid_cents"]
            .clone();
    assert_eq!(left, 0);
    let payments = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ada}/payments"),
        None,
    )
    .await);
    assert_eq!(
        (
            payments[0]["status"].clone(),
            payments[0]["void_reason"].clone(),
            payments[0]["can_void"].clone()
        ),
        (
            json!("cancelled"),
            json!("Registrato sulla persona sbagliata"),
            json!(false)
        )
    );
    assert_eq!(
        call(
            &ctx,
            &c,
            "POST",
            &void_path,
            Some(json!({"reason": "Di nuovo"}))
        )
        .await
        .status,
        404
    );
}

#[laravel::test]
async fn erogazione_liberale_con_ricevuta(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let entity = crate::common::section_entity(tenant, &unit).await;
    tenancy::run(tenant, async || {
        create!(LegalEntityRegistration {
            legal_entity_id: entity,
            registry: "runts",
            number: "123",
        })
        .await
    })
    .await
    .unwrap();
    let ada = person(&ctx, &c, "Ada", "1980-01-01").await;
    let give = |method: &str, cents: i64| {
        json!({"legal_entity_id": entity, "donor_person_id": ada, "amount_cents": cents, "method": method,
               "received_on": "2026-11-02"})
    };
    let traced = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/donations",
        Some(give("bank_transfer", 10000)),
    )
    .await);
    assert_eq!(traced["receipt"]["number"], "2026/0001");
    assert_eq!(traced["deductible"], true);
    let cash = ok(call(&ctx, &c, "POST", "/api/donations", Some(give("cash", 2000))).await);
    assert_eq!(
        cash["receipt"]["number"], "2026/0002",
        "numerazione propria delle erogazioni"
    );
    assert_eq!(cash["deductible"], false, "in contanti niente detrazione");

    let summary = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ada}/tax-summary?year=2026"),
        None,
    )
    .await);
    assert_eq!(summary.as_array().unwrap().len(), 1);
    assert_eq!(
        (
            summary[0]["rule"].clone(),
            summary[0]["deductible_cents"].clone()
        ),
        (json!("donation_ets"), json!(10000))
    );
    let payments = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ada}/payments"),
        None,
    )
    .await);
    assert!(
        payments
            .as_array()
            .unwrap()
            .iter()
            .all(|p| p["receipt_number"].is_string())
    );
}

#[laravel::test]
async fn modifica_delle_settimane_pagate(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "grest-mod", "name": "Grest",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/options"), Some(json!({"options": [
        {"code": "settimana", "label": "Settimana", "min_choices": 1, "max_choices": 3, "choices": [
            {"code": "s1", "label": "Prima"}, {"code": "s2", "label": "Seconda", "price_cents": 5000},
            {"code": "s3", "label": "Terza", "price_cents": 5000}]}]}))).await);
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/offers/{offer}"), None).await);
    let choice = |code: &str| -> String {
        detail["options"][0]["choices"]
            .as_array()
            .unwrap()
            .iter()
            .find(|ch| ch["code"] == code)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let kid = person(&ctx, &c, "Teo", "2016-01-01").await;
    let enrollment = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": kid, "choices": [choice("s1"), choice("s2")]})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let charges_path = format!("/api/persons/{kid}/charges");
    let rate =
        ok(call(&ctx, &c, "GET", &charges_path, None).await)[0]["installments"][0]["id"].clone();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": kid, "method": "cash",
        "amount_cents": 5000, "received_on": "2026-11-02", "installment_ids": [rate]})),
    )
    .await);

    let path = format!("/api/enrollments/{enrollment}/choices");
    let none = call(&ctx, &c, "PUT", &path, Some(json!({"choices": []}))).await;
    assert_eq!(none.body["error"]["code"], "enrollment.choices_invalid");
    let changed = ok(call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"choices": [choice("s1"), choice("s3")]})),
    )
    .await);
    assert_eq!(
        (
            changed["added_cents"].clone(),
            changed["removed_cents"].clone(),
            changed["released_cents"].clone()
        ),
        (json!(5000), json!(5000), json!(5000))
    );
    // la seconda settimana vale zero e il pagato è libero; la terza è da pagare
    let charges = ok(call(&ctx, &c, "GET", &charges_path, None).await);
    let mut due: Vec<i64> = charges
        .as_array()
        .unwrap()
        .iter()
        .map(|ch| {
            ch["list_amount_cents"].as_i64().unwrap() + ch["adjustments_cents"].as_i64().unwrap()
        })
        .collect();
    due.sort();
    assert_eq!(due, [0, 5000]);
    let payments = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{kid}/payments"),
        None,
    )
    .await);
    assert_eq!(payments[0]["available_cents"], 5000);
    // rimettere la seconda settimana la riattiva
    let back = ok(call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"choices": [choice("s1"), choice("s2"), choice("s3")]})),
    )
    .await);
    assert_eq!(back["added_cents"], 5000);

    // una settimana aggiunta dopo prende gli stessi sconti che avrebbe avuto all'iscrizione
    ok(call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"choices": [choice("s1"), choice("s2")]})),
    )
    .await);
    let saved = call(
        &ctx,
        &c,
        "PUT",
        "/api/price-rules",
        Some(json!({"code": "ragazzi", "name": "Ragazzi",
        "condition": {"field": "person.is_minor", "op": "eq", "value": true},
        "effect": {"percent": -10}, "combinable": true})),
    )
    .await;
    assert_eq!(saved.status, 204, "{}", saved.body);
    let again = ok(call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(json!({"choices": [choice("s1"), choice("s2"), choice("s3")]})),
    )
    .await);
    assert_eq!(again["added_cents"], 4500, "{again}");
}

#[laravel::test]
async fn codice_promo_con_una_regola(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let saved = call(
        &ctx,
        &c,
        "PUT",
        "/api/price-rules",
        Some(json!({"code": "estate", "name": "Promo estate",
        "condition": {"field": "enrollment.promo_code", "op": "eq", "value": "ESTATE"},
        "effect": {"percent": -15}, "combinable": true})),
    )
    .await;
    assert_eq!(saved.status, 204, "{}", saved.body);
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "camp", "name": "Camp",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(json!([{"code": "quota", "label": "Quota",
        "amount_cents": 10000, "revenue_nature": "specific_consideration"}])),
    )
    .await);
    let path = format!("/api/offers/{offer}/enrollments");
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    let bea = person(&ctx, &c, "Bea", "1990-01-01").await;
    let with_code = ok(call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(json!({"person_id": ada, "promo_code": " estate "})),
    )
    .await);
    let without = ok(call(&ctx, &c, "POST", &path, Some(json!({"person_id": bea}))).await);
    assert_eq!(
        (
            with_code["amount_cents"].clone(),
            without["amount_cents"].clone()
        ),
        (json!(8500), json!(10000))
    );
    let bad = call(
        &ctx,
        &c,
        "POST",
        &path,
        Some(
            json!({"person_id": person(&ctx, &c, "Cia", "1990-01-01").await,
        "promo_code": "sconto!"}),
        ),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "enrollment.choices_invalid");
}

#[laravel::test]
async fn quota_pagata_dal_comune_con_voucher(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "basket", "name": "Basket",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(json!([{"code": "quota", "label": "Quota",
        "amount_cents": 6000, "revenue_nature": "specific_consideration"}])),
    )
    .await);
    let kid = person(&ctx, &c, "Teo", "2015-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": kid})),
    )
    .await);
    let charges_path = format!("/api/persons/{kid}/charges");
    let rate =
        ok(call(&ctx, &c, "GET", &charges_path, None).await)[0]["installments"][0]["id"].clone();
    let comune = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Comune di Sona"})),
    )
    .await)["id"]
        .clone();
    let pay = |body: Value| {
        let ctx = &ctx;
        let c = c.clone();
        async move { call(ctx, &c, "POST", "/api/payments", Some(body)).await }
    };
    let mixed = pay(
        json!({"payer_person_id": kid, "payer_organization_id": comune, "method": "voucher",
        "amount_cents": 3000, "received_on": "2026-11-02", "installment_ids": [rate]}),
    )
    .await;
    assert_eq!(
        mixed.body["error"]["code"], "payment.invalid",
        "il voucher lo paga solo l'organizzazione"
    );
    let voucher = ok(pay(
        json!({"payer_organization_id": comune, "method": "voucher", "note": "Dote sport 2026",
        "amount_cents": 3000, "received_on": "2026-11-02", "installment_ids": [rate]}),
    )
    .await);
    assert!(
        voucher["receipt"].is_null(),
        "niente ricevuta alla famiglia"
    );
    let family = ok(pay(json!({"payer_person_id": kid, "method": "cash",
        "amount_cents": 3000, "received_on": "2026-11-02", "installment_ids": [rate]}))
    .await);
    assert!(family["receipt"]["number"].is_string());
    let paid =
        ok(call(&ctx, &c, "GET", &charges_path, None).await)[0]["installments"][0]["paid_cents"]
            .clone();
    assert_eq!(paid, 6000);
    let payments = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{kid}/payments"),
        None,
    )
    .await);
    assert!(
        payments
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["method"] == "voucher" && p["payer_name"] == "Comune di Sona")
    );
}

#[laravel::test]
async fn pacchetto_multisport_ripartito_fra_sezioni(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let units = ok(call(&ctx, &c, "GET", "/api/units", None).await);
    let entity = units[0]["legal_entity_id"].clone();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/units",
        Some(json!({"code": "basket", "name": "Basket",
        "legal_entity_id": entity, "active": true})),
    )
    .await);
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "multisport", "name": "Multisport",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let prices = |split: Value| {
        json!([{"code": "pacchetto", "label": "Pacchetto", "amount_cents": 30000,
        "revenue_nature": "specific_consideration", "section_split": split}])
    };
    let path = format!("/api/offers/{offer}/prices");
    let wrong = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(prices(json!([{"section": "oratorio", "share_bp": 6000},
        {"section": "basket", "share_bp": 3000}]))),
    )
    .await;
    assert_eq!(
        wrong.body["error"]["code"], "price.invalid",
        "le quote fanno il 100%"
    );
    let unknown = call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(prices(json!([{"section": "oratorio", "share_bp": 6000},
        {"section": "tennis", "share_bp": 4000}]))),
    )
    .await;
    assert_eq!(unknown.body["error"]["code"], "price.invalid");
    ok(call(
        &ctx,
        &c,
        "PUT",
        &path,
        Some(prices(json!([{"section": "oratorio", "share_bp": 6000},
        {"section": "basket", "share_bp": 4000}]))),
    )
    .await);

    let ada = person(&ctx, &c, "Ada", "2012-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": ada})),
    )
    .await);
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ada}/charges"),
        None,
    )
    .await);
    let installment = charges[0]["installments"][0]["id"].clone();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": ada, "method": "cash",
        "amount_cents": 30000, "received_on": "2026-11-02", "installment_ids": [installment]})),
    )
    .await);
    let report = ok(call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/revenue/by-section?legal_entity_id={}&from=2026-11-01&to=2026-11-30",
            entity.as_str().unwrap()
        ),
        None,
    )
    .await);
    let split: Vec<(&str, i64)> = report
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["section"].as_str().unwrap(),
                r["amount_cents"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(split, [("basket", 12000), ("oratorio", 18000)]);
    let file = call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/revenue/by-section/export?legal_entity_id={}&from=2026-11-01&to=2026-11-30",
            entity.as_str().unwrap()
        ),
        None,
    )
    .await;
    assert!(String::from_utf8_lossy(&file.raw).contains("120,00"));

    // atteso e incassato per sezione: l'incassato torna con le ricevute del periodo
    let overview = ok(call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/revenue/overview?legal_entity_id={}&from=2026-01-01&to=2027-12-31",
            entity.as_str().unwrap()
        ),
        None,
    )
    .await);
    assert_eq!(overview["collected_cents"], 30000, "{overview}");
    assert_eq!(overview["receipts_cents"], overview["collected_cents"]);
    assert_eq!(overview["credit_notes_cents"], 0);
    assert_eq!(overview["refunded_cents"], 0);
    assert_eq!(overview["to_credit_cents"], 0);
    assert_eq!(overview["free_cents"], 0);
    assert_eq!(overview["unreceipted_cents"], 0);
    let sections: Vec<(&str, i64, i64)> = overview["sections"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["section"].as_str().unwrap(),
                r["expected_cents"].as_i64().unwrap(),
                r["collected_cents"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        sections,
        [("basket", 12000, 12000), ("oratorio", 18000, 18000)]
    );
}

#[laravel::test]
async fn tariffa_del_grest_sul_numero_di_settimane(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "grest-t", "name": "Grest",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/prices"),
        Some(json!([{"code": "quota", "label": "Quota",
        "amount_cents": 5500, "revenue_nature": "specific_consideration"}])),
    )
    .await);
    let weeks: Vec<Value> = (1..=4)
        .map(|w| json!({"code": format!("s{w}"), "label": format!("Settimana {w}")}))
        .collect();
    let halves: Vec<Value> = (1..=4)
        .map(|w| json!({"code": format!("m{w}"), "label": format!("Mezza giornata {w}")}))
        .collect();
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/options"), Some(json!({"options": [
        {"code": "settimana", "label": "Settimane", "min_choices": 1, "max_choices": 4, "choices": weeks},
        {"code": "mezza", "label": "Mezza giornata", "min_choices": 0, "max_choices": 4, "choices": halves}]}))).await);
    // la regola nasce dopo le opzioni: il catalogo conosce `settimana` e `mezza`
    // 55/100/150/190 € a giornata intera, 35/60/95/130 a mezza: la quota è la prima settimana
    let saved = call(
        &ctx,
        &c,
        "PUT",
        "/api/price-rules",
        Some(json!({"code": "settimane", "name": "Tariffa a settimane",
        "condition": {"field": "enrollment.offer", "op": "eq", "value": "grest-t"},
        "effect": {"formula": "[0, 5500, 10000, 15000, 19000][enrollment.choices.settimana - enrollment.choices.mezza] + [0, 3500, 6000, 9500, 13000][enrollment.choices.mezza] - base"},
        "combinable": true})),
    )
    .await;
    assert_eq!(saved.status, 204, "{}", saved.body);
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/offers/{offer}"), None).await);
    let choice = |code: &str| -> String {
        detail["options"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|o| o["choices"].as_array().unwrap().clone())
            .find(|ch| ch["code"] == code)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let path = format!("/api/offers/{offer}/enrollments");
    let mut totals = vec![];
    for (name, codes) in [
        ("Ada", vec!["s1", "s2"]),
        ("Bea", vec!["s1", "s2", "s3", "m3"]),
        ("Cia", vec!["s1", "s2", "s3", "s4"]),
    ] {
        let p = person(&ctx, &c, name, "2016-01-01").await;
        let choices: Vec<String> = codes.iter().map(|code| choice(code)).collect();
        let e = ok(call(
            &ctx,
            &c,
            "POST",
            &path,
            Some(json!({"person_id": p, "choices": choices})),
        )
        .await);
        totals.push(e["amount_cents"].clone());
    }
    assert_eq!(totals, vec![json!(10000), json!(13500), json!(19000)]);
}

#[laravel::test]
async fn stagione_chiusa_non_prende_iscrizioni(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let season_body = |status: &str| json!({"code": "2027", "starts_on": "2027-01-01", "ends_on": "2027-12-31", "status": status});
    let season = ok(call(&ctx, &c, "POST", "/api/seasons", Some(season_body("open"))).await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let grest = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "grest-2027", "name": "Grest 2027", "offer_type_id": kind, "section_id": unit,
            "season_id": season, "status": "published", "starts_on": "2027-06-14", "ends_on": "2027-07-09"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // stagione chiusa: le sue offerte non prendono iscrizioni nuove; riaperta, sì
    let path = format!("/api/seasons/{season}");
    ok(call(&ctx, &c, "PUT", &path, Some(season_body("closed"))).await);
    let kid = person(&ctx, &c, "Ada", "2016-01-01").await;
    let enroll = format!("/api/offers/{grest}/enrollments");
    let closed = call(&ctx, &c, "POST", &enroll, Some(json!({"person_id": kid}))).await;
    assert_eq!(closed.body["error"]["code"], "offer.closed");
    ok(call(&ctx, &c, "PUT", &path, Some(season_body("open"))).await);
    ok(call(&ctx, &c, "POST", &enroll, Some(json!({"person_id": kid}))).await);
}

#[laravel::test]
async fn iscritti_di_tutte_le_offerte_col_dovuto(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let mut offers = Vec::new();
    for code in ["solfeggio", "coro"] {
        let id = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/offers",
            Some(json!({"code": code, "name": code,
            "offer_type_id": kind, "section_id": unit, "status": "published"})),
        )
        .await)["id"]
            .as_str()
            .unwrap()
            .to_owned();
        offers.push(id);
    }
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{}/prices", offers[0]),
        Some(json!([{"code": "retta",
        "label": "Retta", "amount_cents": 3000, "revenue_nature": "specific_consideration"}])),
    )
    .await);
    let ada = person(&ctx, &c, "Ada", "1990-01-01").await;
    let bea = person(&ctx, &c, "Bea", "1991-01-01").await;
    for (offer, who) in [(&offers[0], &ada), (&offers[1], &ada), (&offers[1], &bea)] {
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/offers/{offer}/enrollments"),
            Some(json!({"person_id": who})),
        )
        .await);
    }
    let (ctx, c) = (&ctx, &c);
    let list = |q: &'static str| async move {
        ok(call(ctx, c, "GET", &format!("/api/enrollments{q}"), None).await)
    };

    let all = list("").await;
    assert_eq!(all["total"], 3);
    let paying: Vec<&Value> = all["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["due_cents"] == 3000)
        .collect();
    assert_eq!(paying.len(), 1);
    assert_eq!(
        (
            paying[0]["open_cents"].as_i64(),
            paying[0]["paid_cents"].as_i64()
        ),
        (Some(3000), Some(0))
    );
    assert_eq!(list("?q=bea").await["total"], 1);
    assert_eq!(list("?payment=open").await["total"], 1);
    assert_eq!(list("?status=withdrawn,rejected").await["total"], 0);
    let one = format!("/api/enrollments?offer={}", offers[1]);
    assert_eq!(ok(call(ctx, c, "GET", &one, None).await)["total"], 2);
    let paged = list("?per_page=2&page=2").await;
    assert_eq!(
        (
            paged["total"].as_i64(),
            paged["items"].as_array().unwrap().len()
        ),
        (Some(3), 1)
    );
    // la stessa somma nell'elenco dell'offerta
    let of = ok(call(
        ctx,
        c,
        "GET",
        &format!("/api/offers/{}/enrollments", offers[0]),
        None,
    )
    .await);
    assert_eq!(of[0]["due_cents"], 3000);
    let bad = call(ctx, c, "GET", "/api/enrollments?offer=x", None).await;
    assert_eq!(bad.status, 400);
}

#[laravel::test]
async fn supplementi_col_piano_del_corso(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/installment-plans",
        Some(json!({"code": "due-rate", "name": "Due rate",
        "lines": [{"share_bp": 5000, "due_rule": {"kind": "fixed", "date": "2026-11-30"}},
                  {"share_bp": 5000, "due_rule": {"kind": "fixed", "date": "2027-02-28"}}]})),
    )
    .await);
    let (unit, kind) = structure(&ctx, &c).await;
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "banda", "name": "Banda",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    // il prezzo è nelle scelte: il corso a 0 € porta solo il piano
    ok(call(&ctx, &c, "PUT", &format!("/api/offers/{offer}/prices"), Some(json!([
        {"code": "corso", "label": "Corso", "amount_cents": 0, "revenue_nature": "specific_consideration",
         "installment_plan": "due-rate"}]))).await);
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/options"),
        Some(json!({"options": [
        {"code": "durata", "label": "Durata", "min_choices": 1, "max_choices": 1, "choices": [
            {"code": "30", "label": "30 minuti", "price_cents": 10000}]}]})),
    )
    .await);
    let detail = ok(call(&ctx, &c, "GET", &format!("/api/offers/{offer}"), None).await);
    let choice = detail["options"][0]["choices"][0]["id"].clone();
    let kid = person(&ctx, &c, "Teo", "2016-01-01").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": kid, "choices": [choice], "enrolled_on": "2026-10-01"})),
    )
    .await);
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{kid}/charges"),
        None,
    )
    .await);
    assert_eq!(charges.as_array().unwrap().len(), 1, "{charges}");
    let rates: Vec<(String, i64)> = charges[0]["installments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["due_date"].as_str().unwrap().to_owned(),
                r["amount_cents"].as_i64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        rates,
        [
            ("2026-11-30".to_owned(), 5000),
            ("2027-02-28".to_owned(), 5000)
        ]
    );
}

//! Tessere di affiliazione in blocco con il file per il portale dell'ente, e rinnovo in blocco
//! delle quote dei soci.

use crate::common::{Ctx, login, send, setup};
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

#[laravel::test]
async fn tessere_in_blocco_e_file_per_il_portale(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let anbima = ok(call(
        &ctx,
        &c,
        "PUT",
        "/api/affiliation-bodies",
        Some(json!({"code": "anbima", "name": "ANBIMA", "kind": "national_network"})),
    )
    .await)["id"]
        .clone();
    let mut people = vec![];
    for first in ["Ada", "Ugo"] {
        let body = json!({"first_name": first, "last_name": "Rossi", "birth_date": "1980-01-01", "city": "Sona"});
        people.push(
            ok(call(&ctx, &c, "POST", "/api/persons", Some(body)).await)["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    let cards = json!({"person_ids": people, "affiliation_body_id": anbima, "card_type": "musicante",
        "valid_from": "2027-01-01", "valid_to": "2027-12-31", "insurance": "Base"});
    let first = ok(call(&ctx, &c, "POST", "/api/cards", Some(cards.clone())).await);
    assert_eq!(first["created"], 2);
    let again = ok(call(&ctx, &c, "POST", "/api/cards", Some(cards)).await);
    assert_eq!(
        (
            again["created"].as_i64(),
            again["skipped"].as_array().unwrap().len()
        ),
        (Some(0), 2),
        "niente doppioni"
    );

    let list =
        ok(call(&ctx, &c, "GET", "/api/cards?valid_on=2027-06-01", None).await)["items"].clone();
    let card = list[0]["id"].as_str().unwrap();
    assert_eq!(
        call(
            &ctx,
            &c,
            "PUT",
            &format!("/api/cards/{card}/number"),
            Some(json!({"card_number": "A-123"}))
        )
        .await
        .status,
        204
    );

    let csv = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!(
            "/api/cards/export?affiliation_body_id={}",
            anbima.as_str().unwrap()
        ),
        Some(&c),
        None,
    )
    .await;
    assert_eq!(csv.status, 200);
    let csv = String::from_utf8(csv.raw).unwrap();
    assert!(
        csv.starts_with("\u{feff}Cognome;Nome;Codice fiscale"),
        "{csv}"
    );
    assert!(
        csv.contains("A-123") && csv.contains("musicante") && csv.contains("Sona"),
        "{csv}"
    );
    assert_eq!(csv.lines().count(), 3, "intestazione e due tessere");
    let person_cards = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{}/cards", people[1]),
        None,
    )
    .await);
    assert_eq!(person_cards[0]["body_name"], "ANBIMA");
}

#[laravel::test]
async fn rinnovo_in_blocco(app: laravel::Application) {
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
        Some(json!({"code": "banda", "name": "Banda",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await)["id"]
        .clone();
    let kind = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-types",
        Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01",
        "admission_mode": "delegated"})),
    )
    .await)["id"]
        .clone();
    let mut ids = vec![];
    for name in ["Eva", "Ivo"] {
        let p = ok(call(
            &ctx,
            &c,
            "POST",
            "/api/persons",
            Some(json!({"first_name": name, "last_name": "Neri"})),
        )
        .await)["id"]
            .clone();
        ids.push(
            ok(call(
                &ctx,
                &c,
                "POST",
                "/api/memberships",
                Some(json!({"legal_entity_id": entity, "party_id": p,
            "membership_type_id": kind, "category": "ordinario", "admitted_on": "2020-01-01"})),
            )
            .await)["id"]
                .clone(),
        );
    }
    let renewal = json!({"membership_ids": ids, "paid_on": "2027-02-15"});
    let first = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/memberships/renewal",
        Some(renewal.clone()),
    )
    .await);
    assert_eq!(first["renewed"], 2);
    let again = ok(call(&ctx, &c, "POST", "/api/memberships/renewal", Some(renewal)).await);
    assert_eq!(
        (
            again["renewed"].as_i64(),
            again["skipped"].as_array().unwrap().len()
        ),
        (Some(0), 2),
        "già coperti"
    );
    let book = ok(call(&ctx, &c, "GET", "/api/memberships", None).await);
    assert!(
        book.as_array()
            .unwrap()
            .iter()
            .all(|m| m["covered_until"] == "2027-12-31")
    );
}

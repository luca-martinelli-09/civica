//! Le prenotazioni dal portale per un minore della famiglia: chi prenota dev'essere un tutore che
//! può firmare, dà i consensi obbligatori che mancano e firma secondo la regola dello spazio
//! (basta uno, uno con la dichiarazione, entrambi: allora la prenotazione aspetta la segreteria,
//! che raccoglie l'altra firma e conferma). Per un adulto non cambia nulla.

use crate::common::{login, setup};
use crate::offerte::{call, ok};
use app::tenancy;
use serde_json::{Value, json};

fn years_ago(y: i64) -> String {
    (tenancy::today_offline() - chrono::Duration::days(365 * y + 30)).to_string()
}

#[laravel::test]
async fn minori_tutori_e_consensi_nella_prenotazione_del_portale(app: laravel::Application) {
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
        Some(json!({"code": "polisportiva", "name": "Polisportiva",
            "legal_form": "asd", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await));
    let unit = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/units",
        Some(
            json!({"code": "tennis", "name": "Tennis", "legal_entity_id": entity, "active": true}),
        ),
    )
    .await));
    let space = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/spaces",
        Some(json!({"section_id": unit, "code": "campo", "name": "Campo"})),
    )
    .await));
    let mornings: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["09:00", "12:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let rule = async |r: &str| {
        let res = call(&ctx, &c, "PUT", &format!("/api/spaces/{space}/booking-settings"),
            Some(json!({"status": "published", "opening_hours": mornings,
                "booking_rules": {"slot_minutes": 180, "payment_methods": ["on_site"], "guardian_signature_rule": r}})))
        .await;
        assert_eq!(res.status, 204, "{}", res.body);
    };
    rule("one").await;
    let wrong = call(&ctx, &c, "PUT", &format!("/api/spaces/{space}/booking-settings"),
        Some(json!({"status": "published", "opening_hours": mornings,
            "booking_rules": {"slot_minutes": 180, "payment_methods": ["on_site"], "guardian_signature_rule": "tutti"}})))
    .await;
    assert_eq!(
        wrong.body["error"]["detail"], "firme dei tutori",
        "{}",
        wrong.body
    );

    let privacy = id(ok(call(
        &ctx,
        &c,
        "POST",
        "/api/notices",
        Some(
            json!({"legal_entity_id": entity, "kind": "privacy", "version": "2027", "locale": "it",
            "title": "Informativa privacy", "body": "Testo.", "guardian_signature_rule": "one"}),
        ),
    )
    .await));
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/notices/{privacy}/publication"),
        None,
    )
    .await);

    let person =
        async |body: Value| id(ok(call(&ctx, &c, "POST", "/api/persons", Some(body)).await));
    let mom = person(
        json!({"first_name": "Marta", "last_name": "Neri", "birth_date": "1985-02-01",
        "email": "marta@example.org"}),
    )
    .await;
    let dad = person(
        json!({"first_name": "Piero", "last_name": "Neri", "birth_date": "1983-05-01",
        "email": "piero@example.org"}),
    )
    .await;
    let kid =
        person(json!({"first_name": "Tea", "last_name": "Neri", "birth_date": years_ago(11)}))
            .await;
    let guardian = async |g: &str, sign: bool| {
        ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": g, "ward_id": kid, "kind": "parent",
            "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": sign})))
        .await);
    };
    guardian(&mom, true).await;
    // il papà vede la figlia nel portale ma non può firmare per lei
    guardian(&dad, false).await;
    let m = crate::portale::account_for(&ctx, &c, &mom, "marta@example.org").await;
    let d = crate::portale::account_for(&ctx, &c, &dad, "piero@example.org").await;

    let mut day = 0;
    let mut next_slot = async || {
        day += 1;
        let on = tenancy::today_offline() + chrono::Duration::days(day);
        ok(call(
            &ctx,
            &c,
            "GET",
            &format!("/api/spaces/{space}/slots?day={on}"),
            None,
        )
        .await)[0]["starts_at"]
            .clone()
    };
    let book = |who: &str, at: Value, extra: Value| {
        let mut body = json!({"space_id": space, "person_id": who, "starts_at": at, "payment_method": "on_site"});
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        body
    };

    // un adulto prenota come sempre, senza consensi né firme
    let at = next_slot().await;
    let mine = ok(call(
        &ctx,
        &m,
        "POST",
        "/api/bookings",
        Some(book(&mom, at, json!({}))),
    )
    .await);
    assert_eq!(mine["status"], "confirmed");
    let none = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/bookings/{}/signatures", id(mine)),
        None,
    )
    .await);
    assert_eq!(none, json!([]));

    // cosa chiede lo spazio per la figlia
    let needs = ok(call(
        &ctx,
        &m,
        "GET",
        &format!("/api/portal/spaces/{space}/booking-needs"),
        None,
    )
    .await);
    assert_eq!(needs["guardian_signature_rule"], "one");
    assert_eq!(needs["notices"][0]["id"], privacy.as_str());
    assert_eq!(needs["minors"][0]["person_id"], kid.as_str());
    assert_eq!(needs["minors"][0]["can_sign"], true);
    assert_eq!(needs["minors"][0]["other_guardian"], false);
    assert_eq!(needs["minors"][0]["missing_notices"], json!([privacy]));

    // chi non può firmare per la minore non prenota per lei
    let at = next_slot().await;
    let r = call(
        &ctx,
        &d,
        "POST",
        "/api/bookings",
        Some(book(&kid, at.clone(), json!({}))),
    )
    .await;
    assert_eq!(r.status, 400, "{}", r.body);
    assert_eq!(r.body["error"]["code"], "booking.guardian_required");
    assert_eq!(
        r.body["error"]["fields"]["person_id"],
        "booking.guardian_required"
    );

    // senza il consenso obbligatorio no, col campo
    let r = call(
        &ctx,
        &m,
        "POST",
        "/api/bookings",
        Some(book(&kid, at.clone(), json!({}))),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "booking.consent_required",
        "{}",
        r.body
    );
    assert_eq!(
        r.body["error"]["fields"]["consents"],
        "booking.consent_required"
    );
    assert_eq!(r.body["error"]["detail"], "Informativa privacy");

    // con il consenso: confermata, firmata dalla mamma, consenso registrato
    let consents = json!({"consents": [{"person_id": kid, "notice_id": privacy}]});
    let b = ok(call(
        &ctx,
        &m,
        "POST",
        "/api/bookings",
        Some(book(&kid, at, consents.clone())),
    )
    .await);
    assert_eq!(b["status"], "confirmed");
    let s = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/bookings/{}/signatures", id(b)),
        None,
    )
    .await);
    assert_eq!(s[0]["person_id"], kid.as_str());
    assert_eq!(s[0]["signatures"]["complete"], true, "{s}");
    assert_eq!(s[0]["signatures"]["signed"][0]["guardian_id"], mom.as_str());
    assert_eq!(s[0]["missing_consents"], json!([]));
    // dato una volta, il consenso non si chiede più
    let at = next_slot().await;
    let again = ok(call(
        &ctx,
        &m,
        "POST",
        "/api/bookings",
        Some(book(&kid, at, json!({}))),
    )
    .await);
    assert_eq!(again["status"], "confirmed");

    // un secondo tutore che firma: con la dichiarazione basta la mamma
    let zia = person(
        json!({"first_name": "Rita", "last_name": "Neri", "birth_date": "1979-03-01",
        "email": "rita@example.org"}),
    )
    .await;
    guardian(&zia, true).await;
    rule("one_with_declaration").await;
    let at = next_slot().await;
    let r = call(
        &ctx,
        &m,
        "POST",
        "/api/bookings",
        Some(book(&kid, at.clone(), json!({}))),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "booking.declaration_required",
        "{}",
        r.body
    );
    assert_eq!(
        r.body["error"]["fields"]["declaration"],
        "booking.declaration_required"
    );
    let b = ok(call(
        &ctx,
        &m,
        "POST",
        "/api/bookings",
        Some(book(&kid, at, json!({"declaration": true}))),
    )
    .await);
    assert_eq!(b["status"], "confirmed");

    // servono entrambi: la prenotazione aspetta la segreteria e l'altra tutrice riceve l'email
    rule("both").await;
    let at = next_slot().await;
    let b = ok(call(
        &ctx,
        &m,
        "POST",
        "/api/bookings",
        Some(book(&kid, at, json!({}))),
    )
    .await);
    assert_eq!(b["status"], "pending");
    let (template, payload) = crate::accesso::last_message(&ctx, &ctx.a, "rita@example.org")
        .await
        .unwrap();
    assert_eq!(template, "booking-signature-needed");
    assert_eq!(payload["ward"], "Tea Neri");
    let booking = id(b);
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/bookings/{booking}/confirmation"),
        None,
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "booking.signatures_missing",
        "{}",
        r.body
    );
    let s = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/bookings/{booking}/signatures"),
        None,
    )
    .await);
    assert_eq!(s[0]["signatures"]["missing"][0]["id"], zia.as_str());
    // il papà non può firmare nemmeno allo sportello
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/bookings/{booking}/signatures"),
        Some(json!({"person_id": kid, "guardian_id": dad})),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "enrollment.signature_not_allowed",
        "{}",
        r.body
    );
    let s = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/bookings/{booking}/signatures"),
        Some(json!({"person_id": kid, "guardian_id": zia})),
    )
    .await);
    assert_eq!(s[0]["signatures"]["complete"], true, "{s}");
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/bookings/{booking}/confirmation"),
        None,
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);

    // la segreteria prenota per la minore senza firme né consensi, come prima
    let at = next_slot().await;
    let desk = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(book(&kid, at, json!({}))),
    )
    .await);
    assert_eq!(desk["status"], "confirmed");

    // ma chi ha la segreteria e prenota per un figlio suo è un genitore come gli altri
    let me = ok(call(&ctx, &c, "GET", "/api/portal/family", None).await)[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mine_kid =
        person(json!({"first_name": "Ugo", "last_name": "Neri", "birth_date": years_ago(9)})).await;
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/guardianships",
        Some(json!({"guardian_id": me, "ward_id": mine_kid,
        "kind": "parent", "can_view": true, "can_enroll": true, "can_pay": true,
        "receives_communications": true, "can_sign": true})),
    )
    .await);
    let at = next_slot().await;
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(book(&mine_kid, at, json!({}))),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "booking.consent_required",
        "{}",
        r.body
    );
}

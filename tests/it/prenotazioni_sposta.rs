//! La segreteria sposta una prenotazione (trascinandola nel calendario o con «Sposta»): un altro
//! orario o un altro spazio coi controlli di una nuova, il prezzo che cambia solo confermandolo
//! (anche già pagato), l'email a chi ha prenotato se lo si chiede, e la voce nel registro.

use crate::common::{Ctx, login, setup};
use crate::offerte::{call, ok, structure};
use app::sql::{self, Fetch as _};
use app::tenancy;
use serde_json::{Value, json};

/// Uno spazio esclusivo, aperto ogni giorno dalle 9 alle 12 a turni di un'ora, col prezzo per turno.
async fn space(ctx: &Ctx, c: &str, unit: &str, code: &str, cents: i64, extra: Value) -> String {
    let id = ok(call(
        ctx,
        c,
        "POST",
        "/api/spaces",
        Some(json!({"section_id": unit, "code": code, "name": code})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let mornings: Value = ["mo", "tu", "we", "th", "fr", "sa", "su"]
        .iter()
        .map(|d| (d.to_string(), json!([["09:00", "12:00"]])))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let mut settings = json!({"status": "published", "opening_hours": mornings,
        "booking_rules": {"slot_minutes": 60, "max_slots": 3, "payment_methods": ["online", "on_site"]},
        "rates": [{"code": "turno", "label": "Turno", "pricing_mode": "per_slot", "amount_cents": cents}]});
    if let (Some(s), Value::Object(extra)) = (settings.as_object_mut(), extra) {
        s.extend(extra);
    }
    let r = call(
        ctx,
        c,
        "PUT",
        &format!("/api/spaces/{id}/booking-settings"),
        Some(settings),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    id
}

/// Il dettaglio di `booking.price_change`, in JSON.
fn detail_of(r: &crate::common::Resp) -> Value {
    assert_eq!(
        r.body["error"]["code"], "booking.price_change",
        "{}",
        r.body
    );
    serde_json::from_str(r.body["error"]["detail"].as_str().unwrap()).unwrap()
}

/// Una persona con l'email `nome@example.org`.
async fn person(ctx: &Ctx, c: &str, first: &str) -> String {
    ok(call(
        ctx,
        c,
        "POST",
        "/api/persons",
        Some(
            json!({"first_name": first, "last_name": "Sposta", "birth_date": "1980-01-01",
                    "email": format!("{}@example.org", first.to_lowercase())}),
        ),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// Le entità del registro della prenotazione, con i campi cambiati.
async fn activity(ctx: &Ctx, c: &str, id: &str) -> Vec<(String, Vec<String>)> {
    ok(call(ctx, c, "GET", &format!("/api/bookings/{id}/activity"), None).await)
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let fields = e["changes"].as_array().unwrap().iter();
            (
                e["entity"].as_str().unwrap().to_owned(),
                fields
                    .map(|f| f["field"].as_str().unwrap().to_owned())
                    .collect(),
            )
        })
        .collect()
}

/// Le email di prenotazione a un indirizzo: modello e dati.
async fn mails(ctx: &Ctx, email: &str) -> Vec<(String, Value)> {
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        sql::query(
            "select template, payload from message where recipient = $1 and template like 'booking%' order by queued_at, id",
        )
        .bind(email)
        .all()
        .await
    })
    .await
    .unwrap()
}

#[laravel::test]
async fn la_segreteria_sposta_orario_e_spazio(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let a = space(&ctx, &c, &unit, "campo-a", 1000, json!({})).await;
    let b = space(&ctx, &c, &unit, "campo-b", 1500, json!({})).await;
    // l'evento a un posto solo
    let event = space(
        &ctx,
        &c,
        &unit,
        "evento",
        0,
        json!({"shared_capacity": 1, "party_max": 1, "rates": []}),
    )
    .await;

    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{a}/slots?day={tomorrow}"),
        None,
    )
    .await);
    let at = |i: usize| slots[i]["starts_at"].as_str().unwrap().to_owned();
    let who =
        |first: &'static str| {
            let (ctx, c) = (&ctx, c.clone());
            async move {
                ok(call(
                ctx,
                &c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first, "last_name": "Sposta", "birth_date": "1980-01-01",
                            "email": format!("{}@example.org", first.to_lowercase())})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
            }
        };
    let (marta, ugo) = (who("Marta").await, who("Ugo").await);
    let book = |person: String, space: String, from: String| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                "/api/bookings",
                Some(
                    json!({"space_id": space, "person_id": person, "starts_at": from,
                            "payment_method": "on_site"}),
                ),
            )
            .await)
        }
    };
    let mine = book(marta.clone(), a.clone(), at(0)).await;
    let id = mine["id"].as_str().unwrap().to_owned();
    let other = book(ugo.clone(), a.clone(), at(2)).await;
    let show = || {
        let (ctx, c, id) = (&ctx, c.clone(), id.clone());
        async move { ok(call(ctx, &c, "GET", &format!("/api/bookings/{id}"), None).await) }
    };
    let put = |body: Value| {
        let (ctx, c, id) = (&ctx, c.clone(), id.clone());
        async move { call(ctx, &c, "PUT", &format!("/api/bookings/{id}"), Some(body)).await }
    };
    let moved = |when: String, space: &str, more: Value| {
        let mut body = json!({"starts_at": when, "slots": 1, "space_id": space, "party_size": 1});
        if let (Some(b), Value::Object(more)) = (body.as_object_mut(), more) {
            b.extend(more);
        }
        body
    };

    // un'ora dopo, stesso spazio: il prezzo resta, l'email dice prima e dopo
    let r = put(moved(at(1), &a, json!({}))).await;
    assert_eq!(r.status, 204, "{}", r.body);
    let now = show().await;
    assert_eq!(
        (now["starts_at"].as_str(), now["amount_cents"].as_i64()),
        (Some(at(1).as_str()), Some(1000))
    );
    let sent = mails(&ctx, "marta@example.org").await;
    let (template, payload) = sent.last().unwrap();
    assert_eq!(template, "booking-moved");
    assert!(payload["before_when"].as_str().unwrap().contains("09:00"));
    assert!(payload["when"].as_str().unwrap().contains("10:00"));

    // sull'orario di Ugo: occupato; nell'evento già pieno: niente posti
    let r = put(moved(at(2), &a, json!({}))).await;
    assert_eq!(
        (r.status.as_u16(), r.body["error"]["code"].as_str()),
        (409, Some("space.busy"))
    );
    let full = book(ugo.clone(), event.clone(), at(0)).await;
    assert_eq!(full["status"], "confirmed");
    let r = put(moved(at(0), &event, json!({}))).await;
    assert_eq!(r.body["error"]["code"], "space.busy", "{}", r.body);
    // fuori dalle fasce
    let r = put(moved(at(0).replace("T08", "T05"), &a, json!({}))).await;
    assert_eq!(r.body["error"]["code"], "space.invalid", "{}", r.body);

    // nel campo B il turno costa di più: si conferma, poi l'addebito segue; senza email
    let before = mails(&ctx, "marta@example.org").await.len();
    let r = put(moved(at(1), &b, json!({"notify": false}))).await;
    assert_eq!(
        (r.status.as_u16(), r.body["error"]["code"].as_str()),
        (409, Some("booking.price_change"))
    );
    let detail: Value = serde_json::from_str(r.body["error"]["detail"].as_str().unwrap()).unwrap();
    assert_eq!(
        (
            &detail["before"],
            &detail["after"],
            &detail["shares"],
            &detail["pass"]
        ),
        (&json!(1000), &json!(1500), &json!([]), &Value::Null)
    );
    assert_eq!(show().await["space_id"].as_str(), Some(a.as_str()));
    let r = put(moved(
        at(1),
        &b,
        json!({"notify": false, "confirm_price": true}),
    ))
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let now = show().await;
    assert_eq!(
        (
            now["space_id"].as_str(),
            now["amount_cents"].as_i64(),
            now["due_cents"].as_i64()
        ),
        (Some(b.as_str()), Some(1500), Some(1500))
    );
    assert_eq!(mails(&ctx, "marta@example.org").await.len(), before);
    // il vecchio orario nel campo A è di nuovo libero
    book(ugo.clone(), a.clone(), at(1)).await;

    // pagata (senza ricevuta: con la ricevuta l'importo non cambia, `charge.documented`): senza
    // conferma l'addebito non cambia; due turni costano il doppio
    let r = call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(
            json!({"payer_person_id": marta, "method": "cash", "amount_cents": 1500,
                    "received_on": app::tenancy::today_offline(),
                    "installment_ids": [now["installment_id"]], "issue_receipt": false}),
        ),
    )
    .await;
    assert_eq!(r.status, 201, "{}", r.body);
    let r = put(moved(at(1), &b, json!({"slots": 2}))).await;
    assert_eq!(detail_of(&r)["after"], 3000, "{}", r.body);
    let now = show().await;
    assert_eq!(
        (now["amount_cents"].as_i64(), now["paid"].as_bool()),
        (Some(1500), Some(true))
    );
    let r = put(moved(at(1), &b, json!({"slots": 2, "confirm_price": true}))).await;
    assert_eq!(r.status, 204, "{}", r.body);
    let now = show().await;
    assert_eq!(
        (now["amount_cents"].as_i64(), now["due_cents"].as_i64()),
        (Some(3000), Some(1500))
    );
    assert_eq!(now["ends_at"], slots[2]["ends_at"]);

    // nel registro: lo spazio col nome, prima e dopo
    let activity = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/bookings/{id}/activity"),
        None,
    )
    .await);
    let space_change = activity
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|e| e["changes"].as_array().unwrap())
        .find(|ch| ch["field"] == "space_id")
        .expect("lo spostamento di spazio nel registro");
    assert_eq!(
        (
            space_change["before"].as_str(),
            space_change["after"].as_str()
        ),
        (Some("campo-a"), Some("campo-b"))
    );

    // annullata non si sposta
    let oid = other["id"].as_str().unwrap();
    let r = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/bookings/{oid}/status"),
        Some(json!({"status": "cancelled"})),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/bookings/{oid}"),
        Some(moved(at(0), &a, json!({}))),
    )
    .await;
    assert_eq!(
        r.body["error"]["detail"], "prenotazione chiusa",
        "{}",
        r.body
    );

    // già passata: la segreteria la sposta lo stesso, anche verso il passato, per correggere i dati
    let tenant = ctx.tenant(&ctx.a).await;
    let uid: uuid::Uuid = id.parse().unwrap();
    tenancy::run(tenant, async || {
        sql::query(
            "update booking set starts_at = starts_at - interval '2 days', ends_at = ends_at - interval '2 days' where id = $1",
        )
        .bind(uid)
        .exec()
        .await
    })
    .await
    .unwrap();
    let quiet = json!({"notify": false, "confirm_price": true});
    let r = put(moved(at(0), &b, quiet.clone())).await;
    assert_eq!(r.status, 204, "{}", r.body);
    let week_before = (chrono::DateTime::parse_from_rfc3339(&at(0)).unwrap()
        - chrono::Duration::days(7))
    .to_rfc3339();
    let r = put(moved(week_before.clone(), &b, quiet)).await;
    assert_eq!(r.status, 204, "{}", r.body);
    let row = ok(call(&ctx, &c, "GET", &format!("/api/bookings/{id}"), None).await);
    assert_eq!(
        chrono::DateTime::parse_from_rfc3339(row["starts_at"].as_str().unwrap()).unwrap(),
        chrono::DateTime::parse_from_rfc3339(&week_before).unwrap()
    );
    // gli orari passati sono liberi per la segreteria solo se li chiede (`past=true`)
    let two_weeks = (chrono::DateTime::parse_from_rfc3339(&at(0)).unwrap()
        - chrono::Duration::days(14))
    .date_naive();
    let free = |past: &'static str| {
        let (ctx, c, path) = (
            &ctx,
            c.clone(),
            format!("/api/spaces/{b}/slots?day={two_weeks}{past}"),
        );
        async move {
            ok(call(ctx, &c, "GET", &path, None).await)
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["free"] == true)
        }
    };
    assert!(!free("").await);
    assert!(free("&past=true").await);
    let r = put(json!({"party_size": 1, "tags": ["vip"]})).await;
    assert_eq!(r.status, 204, "{}", r.body);
}

#[laravel::test]
async fn col_carnet_si_spostano_gli_ingressi(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, kind) = structure(&ctx, &c).await;
    let a = space(&ctx, &c, &unit, "campo-a", 1000, json!({})).await;
    let b = space(&ctx, &c, &unit, "campo-b", 1500, json!({})).await;
    let other = space(&ctx, &c, &unit, "campo-c", 1000, json!({})).await;
    // il carnet: tre ingressi sui campi A e B
    let offer = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(
            json!({"code": "carnet", "name": "Carnet campi", "offer_type_id": kind,
                    "section_id": unit, "status": "published"}),
        ),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/offers/{offer}/pass-rule"),
        Some(json!({"units": 3, "valid_days": 90, "space_ids": [a, b]})),
    )
    .await);
    let marta = person(&ctx, &c, "Marta").await;
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": marta})),
    )
    .await);
    let remaining = || {
        let (ctx, c, marta) = (&ctx, c.clone(), marta.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "GET",
                &format!("/api/persons/{marta}/passes"),
                None,
            )
            .await)[0]["remaining"]
                .as_i64()
        }
    };
    let pass = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{marta}/passes"),
        None,
    )
    .await)[0]["id"]
        .clone();
    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{a}/slots?day={tomorrow}"),
        None,
    )
    .await);
    let at = |i: usize| slots[i]["starts_at"].as_str().unwrap().to_owned();
    let book = |space: &str, from: String| {
        let body =
            json!({"space_id": space, "person_id": marta, "starts_at": from, "pass_id": pass});
        let (ctx, c) = (&ctx, c.clone());
        async move { ok(call(ctx, &c, "POST", "/api/bookings", Some(body)).await) }
    };
    let id = book(&a, at(0)).await["id"].as_str().unwrap().to_owned();
    let put = |space: &str, n: i64, more: Value| {
        let mut body = json!({"starts_at": at(0), "slots": n, "space_id": space, "party_size": 1,
                              "notify": false});
        if let (Some(b), Value::Object(more)) = (body.as_object_mut(), more) {
            b.extend(more);
        }
        let (ctx, c, id) = (&ctx, c.clone(), id.clone());
        async move { call(ctx, &c, "PUT", &format!("/api/bookings/{id}"), Some(body)).await }
    };

    // nel campo B, che costa di più: col carnet non si paga, un ingresso resta un ingresso
    let r = put(&b, 1, json!({})).await;
    assert_eq!(r.status, 204, "{}", r.body);
    let now = ok(call(&ctx, &c, "GET", &format!("/api/bookings/{id}"), None).await);
    assert_eq!(
        (
            now["space_id"].as_str(),
            now["amount_cents"].as_i64(),
            now["with_pass"].as_bool()
        ),
        (Some(b.as_str()), Some(0), Some(true))
    );
    assert_eq!(remaining().await, Some(2));

    // due turni: due ingressi invece di uno, solo confermandolo
    let r = put(&b, 2, json!({})).await;
    assert_eq!(
        detail_of(&r),
        json!({"before": 0, "after": 0, "shares": [],
               "pass": {"name": "Carnet campi", "counted": true, "before": 1, "after": 2}})
    );
    assert_eq!(remaining().await, Some(2));
    let r = put(&b, 2, json!({"confirm_price": true})).await;
    assert_eq!(r.status, 204, "{}", r.body);
    assert_eq!(remaining().await, Some(1));

    // dove il carnet non vale, o senza abbastanza ingressi: no
    let r = put(&other, 2, json!({"confirm_price": true})).await;
    assert_eq!(
        (
            r.body["error"]["code"].as_str(),
            r.body["error"]["detail"].as_str()
        ),
        (
            Some("booking.pass_invalid"),
            Some("il titolo non vale per questo spazio")
        )
    );
    book(&a, at(0)).await;
    let r = put(&b, 3, json!({"confirm_price": true})).await;
    assert_eq!(
        (
            r.body["error"]["code"].as_str(),
            r.body["error"]["detail"].as_str()
        ),
        (
            Some("booking.pass_invalid"),
            Some("ingressi del carnet finiti")
        )
    );
    assert_eq!(remaining().await, Some(0));

    // nel registro: gli ingressi da uno a due
    let log = activity(&ctx, &c, &id).await;
    assert!(
        log.iter()
            .any(|(e, f)| e == "pass_use" && f.contains(&"units".to_owned())),
        "{log:?}"
    );
}

#[laravel::test]
async fn a_quote_divise_si_ridivide_il_prezzo(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let a = space(&ctx, &c, &unit, "campo-a", 1000, json!({})).await;
    let b = space(&ctx, &c, &unit, "campo-b", 2001, json!({})).await;
    let (marta, ugo) = (
        person(&ctx, &c, "Marta").await,
        person(&ctx, &c, "Ugo").await,
    );
    let tomorrow = app::tenancy::today_offline() + chrono::Duration::days(1);
    let slots = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/spaces/{a}/slots?day={tomorrow}"),
        None,
    )
    .await);
    let booking = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(json!({"space_id": a, "person_id": marta, "starts_at": slots[0]["starts_at"],
                    "payment_method": "on_site", "participants": [{"person_id": ugo}], "split": true})),
    )
    .await);
    let id = booking["id"].as_str().unwrap().to_owned();
    // Ugo paga la sua quota
    let charges = ok(call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{ugo}/charges"),
        None,
    )
    .await);
    assert_eq!(charges[0]["installments"][0]["amount_cents"], 500);
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/payments",
        Some(json!({"payer_person_id": ugo, "method": "cash",
        "amount_cents": 500, "received_on": app::tenancy::today_offline(),
        "installment_ids": [charges[0]["installments"][0]["id"]], "issue_receipt": false})),
    )
    .await);
    let shares = || {
        let (ctx, c, id) = (&ctx, c.clone(), id.clone());
        async move {
            let now = ok(call(ctx, &c, "GET", &format!("/api/bookings/{id}"), None).await);
            let ugo = &now["participants"][0];
            (
                now["amount_cents"].as_i64(),
                ugo["share_cents"].as_i64(),
                ugo["paid"].as_bool(),
            )
        }
    };
    let put = |more: Value| {
        let mut body = json!({"starts_at": slots[0]["starts_at"], "slots": 1, "space_id": b,
                              "party_size": 2, "notify": false});
        if let (Some(b), Value::Object(more)) = (body.as_object_mut(), more) {
            b.extend(more);
        }
        let (ctx, c, id) = (&ctx, c.clone(), id.clone());
        async move { call(ctx, &c, "PUT", &format!("/api/bookings/{id}"), Some(body)).await }
    };

    // nel campo B: la conferma mostra le quote, anche quella già pagata, che intanto non cambia
    let r = put(json!({})).await;
    assert_eq!(
        detail_of(&r),
        json!({"before": 1000, "after": 2001, "pass": null, "shares": [
            {"name": "Marta Sposta", "before": 500, "after": 1001, "paid": false},
            {"name": "Ugo Sposta", "before": 500, "after": 1000, "paid": true}]})
    );
    assert_eq!(shares().await, (Some(1000), Some(500), Some(true)));
    let r = put(json!({"confirm_price": true})).await;
    assert_eq!(r.status, 204, "{}", r.body);
    assert_eq!(shares().await, (Some(2001), Some(1000), Some(false)));

    // da un centesimo, Ugo non aveva quota: ora ce l'ha
    let cheap = space(&ctx, &c, &unit, "campo-c", 1, json!({})).await;
    let tiny = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/bookings",
        Some(json!({"space_id": cheap, "person_id": marta, "starts_at": slots[1]["starts_at"],
                    "payment_method": "on_site", "participants": [{"person_id": ugo}], "split": true})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/bookings/{tiny}"),
        Some(
            json!({"starts_at": slots[1]["starts_at"], "slots": 1, "space_id": b, "party_size": 2,
                    "notify": false, "confirm_price": true}),
        ),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    let now = ok(call(&ctx, &c, "GET", &format!("/api/bookings/{tiny}"), None).await);
    assert_eq!(
        (
            now["amount_cents"].as_i64(),
            now["participants"][0]["share_cents"].as_i64()
        ),
        (Some(2001), Some(1000))
    );

    // nel registro: le rettifiche dei due addebiti
    let log = activity(&ctx, &c, &id).await;
    assert_eq!(
        log.iter().filter(|(e, _)| e == "charge_adjustment").count(),
        2,
        "{log:?}"
    );
}

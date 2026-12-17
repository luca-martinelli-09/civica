//! L'anagrafica come elenco filtrato: tipo, soci, età, comune, attività, recapiti, date e campi
//! personalizzati, gli stessi su `/parties`, `/persons` e `/organizations`; l'ordine dalle colonne;
//! valori non validi e altro ente.

use crate::common::{login, send, setup};
use crate::offers::{call, ok, structure};
use serde_json::{Value, json};

fn names(rows: &Value) -> Vec<String> {
    rows.as_array()
        .unwrap()
        .iter()
        .map(|r| {
            r["display_name"]
                .as_str()
                .or(r["first_name"].as_str())
                .or(r["name"].as_str())
                .unwrap()
                .to_owned()
        })
        .collect()
}

#[laravel::test]
async fn filtri_e_ordine_dell_anagrafica(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let person = |first: &'static str,
                  birth: &'static str,
                  city: &'static str,
                  email: Option<&'static str>| {
        let (ctx, c) = (&ctx, c.clone());
        async move {
            ok(call(
                ctx,
                &c,
                "POST",
                "/api/persons",
                Some(json!({"first_name": first,
                "last_name": "Filtro", "birth_date": birth, "city": city, "email": email})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned()
        }
    };
    let ada = person("Ada", "2015-03-01", "Sona", Some("ada@example.org")).await;
    person("Bruno", "1990-05-01", "Verona", None).await;
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Circolo Filtro"})),
    )
    .await);

    // Ada è socia, Ada è iscritta a un'attività
    // l'ente della struttura delle offerte vale anche per il libro soci
    let (unit, kind) = structure(&ctx, &c).await;
    let entity =
        ok(call(&ctx, &c, "GET", "/api/structure", None).await)["legal_entities"][0]["id"].clone();
    let socio = ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity,
        "code": "socio", "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01",
        "rollover_day": "10-01", "categories": [{"code": "allievo", "name": "Allievo"}],
        "admission_mode": "board_resolution"}))).await)["id"]
        .clone();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/memberships",
        Some(json!({"legal_entity_id": entity, "party_id": ada,
        "membership_type_id": socio, "category": "allievo", "admitted_on": "2026-01-10", "admission_ref": "Delibera 1/2026"})),
    )
    .await);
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
        "POST",
        &format!("/api/offers/{offer}/enrollments"),
        Some(json!({"person_id": ada, "choices": []})),
    )
    .await);

    let list = |path: &'static str, query: String| {
        let (ctx, c) = (&ctx, c.clone());
        async move { call(ctx, &c, "GET", &format!("{path}?q=filtro&{query}"), None).await }
    };
    let parties = |q: String| {
        let list = &list;
        async move { names(&ok(list("/api/parties", q).await)["items"]) }
    };
    let people = |q: String| {
        let list = &list;
        async move { names(&ok(list("/api/persons", q).await)["items"]) }
    };
    let s = |q: &str| q.to_owned();

    assert_eq!(
        parties(s("")).await,
        ["Circolo Filtro", "Filtro Ada", "Filtro Bruno"]
    );
    assert_eq!(
        parties(s("sort=-name")).await,
        ["Filtro Bruno", "Filtro Ada", "Circolo Filtro"]
    );
    assert_eq!(parties(s("kind=organization")).await, ["Circolo Filtro"]);
    assert_eq!(parties(s("member=true")).await, ["Filtro Ada"]);
    assert_eq!(
        parties(s("member=false")).await,
        ["Circolo Filtro", "Filtro Bruno"]
    );
    assert_eq!(parties(s("member_category=allievo")).await, ["Filtro Ada"]);
    assert!(parties(s("member_category=ordinario")).await.is_empty());
    assert_eq!(parties(s("age=minor")).await, ["Filtro Ada"]);
    assert_eq!(parties(s("age=adult")).await, ["Filtro Bruno"]);
    assert_eq!(parties(s("city=VERONA")).await, ["Filtro Bruno"]);
    assert_eq!(parties(format!("offer={offer}")).await, ["Filtro Ada"]);
    assert_eq!(
        parties(s("without_email=true")).await,
        ["Circolo Filtro", "Filtro Bruno"]
    );
    assert_eq!(parties(s("without_email=false")).await, ["Filtro Ada"]);
    assert_eq!(parties(s("balance_due=true")).await.len(), 0);
    assert_eq!(
        parties(s("consent_missing=privacy")).await,
        ["Filtro Ada", "Filtro Bruno"]
    );
    assert!(parties(s("consent_given=privacy")).await.is_empty());
    assert_eq!(
        parties(s("created_from=2000-01-01&created_to=2999-12-31"))
            .await
            .len(),
        3
    );
    assert!(parties(s("created_from=2999-01-01")).await.is_empty());
    assert_eq!(parties(s("changed_from=2000-01-01")).await.len(), 3);
    assert!(parties(s("changed_to=2000-01-01")).await.is_empty());

    // gli stessi filtri sugli elenchi di un tipo, con le colonne e l'ordine delle persone
    assert_eq!(people(s("member=true")).await, ["Ada"]);
    assert_eq!(people(s("sort=-birth_date")).await, ["Ada", "Bruno"]);
    assert_eq!(people(s("sort=city")).await, ["Ada", "Bruno"]);
    assert_eq!(people(s("age=adult&city=verona")).await, ["Bruno"]);
    let orgs = names(&ok(list("/api/organizations", s("without_email=true")).await)["items"]);
    assert_eq!(orgs, ["Circolo Filtro"]);
    assert!(names(&ok(list("/api/organizations", s("member=true")).await)["items"]).is_empty());
    let page = ok(list("/api/organizations", s("sort=-name&per_page=1")).await);
    assert_eq!(
        (
            page["total"].as_i64(),
            page["items"].as_array().map(Vec::len)
        ),
        (Some(1), Some(1))
    );
    assert_eq!(list("/api/organizations", s("sort=boh")).await.status, 400);

    // «Nessuno»: senza un valore; attività, comune ed età riguardano solo le persone
    assert_eq!(parties(s("empty=offer")).await, ["Filtro Bruno"]);
    assert_eq!(
        parties(s("empty=group")).await,
        ["Filtro Ada", "Filtro Bruno"]
    );
    assert_eq!(
        parties(s("empty=member_category")).await,
        ["Circolo Filtro", "Filtro Bruno"]
    );
    assert_eq!(
        people(s("empty=member_status")).await,
        ["Ada", "Bruno"],
        "Ada è socia, ma l'entità non ha regole di stato"
    );
    assert!(parties(s("empty=city")).await.is_empty());
    assert!(parties(s("empty=age")).await.is_empty());

    for bad in [
        "empty=comune",
        "age=boh",
        "member=forse",
        "sort=eta",
        "custom=nessuno:1",
        "custom=senza-valore",
        "created_from=2026-1-5",
        "offer=abc",
    ] {
        assert_eq!(list("/api/parties", s(bad)).await.status, 400, "{bad}");
    }
    assert_eq!(list("/api/persons", s("sort=eta")).await.status, 400);
    assert_eq!(list("/api/organizations", s("age=boh")).await.status, 400);

    // i comuni per il filtro; dall'altro ente niente di questo
    let cities = ok(call(&ctx, &c, "GET", "/api/parties/cities", None).await);
    assert!(
        cities.as_array().unwrap().iter().any(|c| c == "Verona"),
        "{cities}"
    );
    let altro = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let get_b = |path: &'static str| {
        let (ctx, altro) = (&ctx, altro.clone());
        async move {
            send(&ctx.app, "GET", &ctx.b, path, Some(&altro), None)
                .await
                .body
        }
    };
    assert_eq!(get_b("/api/parties?q=filtro&city=verona").await["total"], 0);
    assert!(
        !get_b("/api/parties/cities")
            .await
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "Verona")
    );
}

#[laravel::test]
async fn filtro_sui_campi_personalizzati(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let group = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-field-groups",
        Some(json!({"code": "musica",
        "name": "Musica", "entity": "party"})),
    )
    .await)["id"]
        .clone();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/custom-fields",
        Some(json!({"group_id": group, "key": "divisa",
        "label": "Ha la divisa", "type": "boolean", "privacy_class": "common"})),
    )
    .await);
    let ada = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ada",
        "last_name": "Campo"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ok(call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Bruno", "last_name": "Campo"})),
    )
    .await);
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/persons/{ada}/custom"),
        Some(json!({"values": {"divisa": true}})),
    )
    .await);

    let get = |q: &'static str| {
        let (ctx, c) = (&ctx, c.clone());
        async move { call(ctx, &c, "GET", &format!("/api/parties?q=campo&{q}"), None).await }
    };
    assert_eq!(
        names(&ok(get("custom=divisa:true").await)["items"]),
        ["Campo Ada"]
    );
    assert_eq!(
        names(&ok(get("custom=divisa:false").await)["items"]),
        Vec::<String>::new()
    );
    assert_eq!(
        names(&ok(get("custom=divisa:").await)["items"]),
        ["Campo Bruno"],
        "chi non ha risposto"
    );
    assert_eq!(get("custom=divisa:forse").await.status, 400);
}

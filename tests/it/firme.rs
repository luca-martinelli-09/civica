//! Firme dei tutori: un campo con pernottamento firmato da entrambi i genitori resta "manca una
//! firma" finché l'altro genitore non firma (che riceve un promemoria); un socio che compie 18
//! anni compare fra le proposte di cambio categoria.

use crate::common::{Ctx, login, send, setup};
use app::tenancy::begin;
use chrono::Duration;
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

fn ok(r: crate::common::Resp) -> Value {
    assert!(r.status.is_success(), "{} {}", r.status, r.body);
    r.body
}

async fn person(ctx: &Ctx, c: &str, body: Value) -> String {
    ok(call(ctx, c, "POST", "/api/persons", Some(body)).await)["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[laravel::test]
async fn campo_con_pernottamento_firmato_da_entrambi(app: laravel::Application) {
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
        Some(json!({"code": "parrocchia", "name": "Parrocchia",
        "legal_form": "aps", "tax_code": "01234567897", "fiscal_year_start_month": 1})),
    )
    .await)["id"]
        .clone();
    let unit = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/units",
        Some(json!({"code": "oratorio", "name": "Oratorio",
        "legal_entity_id": entity, "active": true})),
    )
    .await)["id"]
        .clone();
    let kind = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offer-types",
        Some(json!({"code": "campo", "name": "Campo scuola",
        "delivery": "group", "guardian_signature_rule": "one"})),
    )
    .await)["id"]
        .clone();
    // il tipo chiede un tutore; questo campo, con pernottamento, entrambi
    let camp = ok(call(&ctx, &c, "POST", "/api/offers", Some(json!({"code": "campo-2027", "name": "Campo 2027",
        "offer_type_id": kind, "section_id": unit, "status": "published", "guardian_signature_rule": "both"}))).await)["id"]
        .as_str().unwrap().to_owned();
    let day = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/offers",
        Some(json!({"code": "giornata", "name": "Giornata",
        "offer_type_id": kind, "section_id": unit, "status": "published"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let birth = (app::tenancy::today_offline() - Duration::days(365 * 11)).to_string();
    let kid = person(
        &ctx,
        &c,
        json!({"first_name": "Leo", "last_name": "Sole", "birth_date": birth}),
    )
    .await;
    let mom = person(
        &ctx,
        &c,
        json!({"first_name": "Ada", "last_name": "Sole", "email": "ada@example.org"}),
    )
    .await;
    let dad = person(
        &ctx,
        &c,
        json!({"first_name": "Ugo", "last_name": "Sole", "email": "ugo@example.org"}),
    )
    .await;
    let stranger = person(&ctx, &c, json!({"first_name": "Zeno", "last_name": "Neri"})).await;
    for g in [&mom, &dad] {
        ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": g, "ward_id": kid, "kind": "parent",
            "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    }

    let not_guardian = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{camp}/enrollments"),
        Some(json!({"person_id": kid, "signatures": [{"guardian_id": stranger}]})),
    )
    .await;
    assert_eq!(
        not_guardian.body["error"]["code"],
        "enrollment.signature_not_allowed"
    );
    let enrolled = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{camp}/enrollments"),
        Some(json!({"person_id": kid, "signatures": [{"guardian_id": mom}]})),
    )
    .await);
    assert_eq!(
        enrolled["status"], "pending_signature",
        "manca la firma del secondo tutore"
    );
    let enrollment = enrolled["id"].as_str().unwrap();

    // il papà riceve il promemoria, la mamma che ha già firmato no
    let tenant: Uuid = sqlx::query_scalar("select id from platform.tenant where slug = $1")
        .bind(&ctx.a)
        .fetch_one(&ctx.owner)
        .await
        .unwrap();
    let mut tx = begin(&ctx.pool, tenant).await.unwrap();
    let reminded: Vec<String> =
        sqlx::query_scalar("select recipient from message where template = 'signature-needed'")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
    drop(tx);
    assert_eq!(reminded, ["ugo@example.org"]);

    let signed = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/enrollments/{enrollment}/signatures"),
        Some(json!({"guardian_id": dad})),
    )
    .await);
    assert_eq!(signed["status"], "active");

    // per la giornata basta un tutore (regola del tipo); senza firme resta in attesa
    let waiting = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{day}/enrollments"),
        Some(json!({"person_id": kid})),
    )
    .await);
    assert_eq!(waiting["status"], "pending_signature");
    let one = ok(call(
        &ctx,
        &c,
        "POST",
        &format!(
            "/api/enrollments/{}/signatures",
            waiting["id"].as_str().unwrap()
        ),
        Some(json!({"guardian_id": dad})),
    )
    .await);
    assert_eq!(one["status"], "active");
    // un adulto non ha bisogno di firme
    let adult = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/offers/{day}/enrollments"),
        Some(json!({"person_id": mom})),
    )
    .await);
    assert_eq!(adult["status"], "active");
}

#[laravel::test]
async fn proposta_di_cambio_categoria_a_diciotto_anni(app: laravel::Application) {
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
    let kind = ok(call(&ctx, &c, "POST", "/api/membership-types", Some(json!({"legal_entity_id": entity, "code": "socio",
        "name": "Socio", "period_kind": "fixed", "duration_months": 12, "fixed_start": "01-01",
        "categories": [{"code": "allievo", "name": "Allievo"}, {"code": "ordinario", "name": "Ordinario"}], "minor_categories": ["allievo"], "adult_category": "ordinario",
        "admission_mode": "delegated"}))).await)["id"].clone();
    let adult_birth = (app::tenancy::today_offline() - Duration::days(365 * 18 + 10)).to_string();
    let young_birth = (app::tenancy::today_offline() - Duration::days(365 * 16)).to_string();
    let mut ids = vec![];
    for (name, birth) in [("Eva", adult_birth), ("Ivo", young_birth)] {
        let p = person(
            &ctx,
            &c,
            json!({"first_name": name, "last_name": "Rossi", "birth_date": birth}),
        )
        .await;
        ids.push(
            ok(call(
                &ctx,
                &c,
                "POST",
                "/api/memberships",
                Some(json!({"legal_entity_id": entity, "person_id": p,
            "membership_type_id": kind, "category": "allievo", "admitted_on": "2020-01-01"})),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    let proposals = ok(call(&ctx, &c, "GET", "/api/memberships/coming-of-age", None).await);
    let names: Vec<(&str, &str)> = proposals
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["first_name"].as_str().unwrap(),
                p["proposed_category"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        names,
        [("Eva", "ordinario")],
        "chi ha ancora 16 anni non c'è"
    );
    ok(call(
        &ctx,
        &c,
        "PUT",
        &format!("/api/memberships/{}/category", ids[0]),
        Some(json!({"category": "ordinario"})),
    )
    .await);
    assert_eq!(
        ok(call(&ctx, &c, "GET", "/api/memberships/coming-of-age", None).await),
        json!([])
    );
}

#[laravel::test]
async fn documento_firmato_da_entrambi_i_tutori(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    ok(call(&ctx, &c, "POST", "/api/document-templates", Some(json!({"code": "uscita", "kind": "letter",
        "name": "Autorizzazione all'uscita", "paper": "a4", "html": "<p>{{ person.first_name }}</p>",
        "guardian_signature_rule": "both"}))).await);
    let bad = call(
        &ctx,
        &c,
        "POST",
        "/api/document-templates/uscita/versions",
        Some(json!({"name": "Uscita",
        "paper": "a4", "html": "<p>x</p>", "guardian_signature_rule": "tutti"})),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "template.invalid");

    let birth = (app::tenancy::today_offline() - Duration::days(365 * 10)).to_string();
    let kid = person(
        &ctx,
        &c,
        json!({"first_name": "Leo", "last_name": "Sole", "birth_date": birth}),
    )
    .await;
    let adult = person(
        &ctx,
        &c,
        json!({"first_name": "Ada", "last_name": "Sole", "birth_date": "1980-01-01"}),
    )
    .await;
    let dad = person(&ctx, &c, json!({"first_name": "Ugo", "last_name": "Sole"})).await;
    for g in [&adult, &dad] {
        ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": g, "ward_id": kid, "kind": "parent",
            "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    }
    for who in [&kid, &adult] {
        ok(call(
            &ctx,
            &c,
            "POST",
            &format!("/api/persons/{who}/issued-documents"),
            Some(json!({"code": "uscita"})),
        )
        .await);
    }
    let docs = |who: String| {
        let ctx = &ctx;
        let c = c.clone();
        async move {
            ok(call(
                ctx,
                &c,
                "GET",
                &format!("/api/persons/{who}/issued-documents"),
                None,
            )
            .await)[0]
                .clone()
        }
    };
    assert_eq!(
        docs(adult.clone()).await["signatures"]["complete"],
        true,
        "a un maggiorenne non servono firme"
    );
    let doc = docs(kid.clone()).await;
    assert_eq!(
        (
            doc["signatures"]["complete"].clone(),
            doc["signatures"]["missing"].as_array().unwrap().len()
        ),
        (json!(false), 2)
    );
    let sign = format!(
        "/api/issued-documents/{}/signatures",
        doc["id"].as_str().unwrap()
    );
    assert_eq!(
        call(&ctx, &c, "POST", &sign, Some(json!({"guardian_id": adult})))
            .await
            .status,
        204
    );
    assert_eq!(docs(kid.clone()).await["signatures"]["complete"], false);
    assert_eq!(
        call(&ctx, &c, "POST", &sign, Some(json!({"guardian_id": dad})))
            .await
            .status,
        204
    );
    let signed = docs(kid.clone()).await;
    assert_eq!(
        (
            signed["signatures"]["complete"].clone(),
            signed["signatures"]["signed"].as_array().unwrap().len()
        ),
        (json!(true), 2)
    );
}

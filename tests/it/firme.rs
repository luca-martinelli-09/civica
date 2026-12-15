//! Firme dei tutori: un campo con pernottamento firmato da entrambi i genitori resta "manca una
//! firma" finché l'altro genitore non firma (che riceve un promemoria); un socio che compie 18
//! anni compare fra le proposte di cambio categoria.

use crate::common::{Ctx, login, send, setup};
use app::sql::{self, Fetch as _};
use app::tenancy;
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
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    let reminded = tenancy::run(tenant, async || {
        let reminded: Vec<String> =
            sql::query("select recipient from message where template = 'signature-needed'")
                .scalar_all()
                .await?;
        Ok::<_, laravel::Error>(reminded)
    })
    .await
    .unwrap();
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
                Some(json!({"legal_entity_id": entity, "party_id": p,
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

/// Un minore con due tutori che possono firmare: i due genitori e un estraneo.
async fn family(ctx: &Ctx, c: &str) -> (String, String, String, String) {
    let birth = (app::tenancy::today_offline() - Duration::days(365 * 12)).to_string();
    let kid = person(
        ctx,
        c,
        json!({"first_name": "Lia", "last_name": "Riva", "birth_date": birth}),
    )
    .await;
    let mom = person(ctx, c, json!({"first_name": "Eva", "last_name": "Riva"})).await;
    let dad = person(ctx, c, json!({"first_name": "Max", "last_name": "Riva"})).await;
    let stranger = person(ctx, c, json!({"first_name": "Zeno", "last_name": "Neri"})).await;
    for g in [&mom, &dad] {
        ok(call(ctx, c, "POST", "/api/guardianships", Some(json!({"guardian_id": g, "ward_id": kid, "kind": "parent",
            "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    }
    (kid, mom, dad, stranger)
}

#[laravel::test]
async fn domanda_di_un_minore_firmata_dai_tutori(app: laravel::Application) {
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
        .clone();
    let new_type = |code: &str, rule: Option<&str>| {
        json!({"legal_entity_id": entity, "code": code, "name": code, "period_kind": "fixed",
        "duration_months": 12, "fixed_start": "01-01", "categories": [{"code": "ordinario", "name": "Ordinario"}],
        "admission_mode": "delegated", "guardian_signature_rule": rule})
    };
    let mut types = vec![];
    for (code, rule) in [("entrambi", Some("both")), ("uno", None)] {
        types.push(
            ok(call(
                &ctx,
                &c,
                "POST",
                "/api/membership-types",
                Some(new_type(code, rule)),
            )
            .await)["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }
    let bad = call(
        &ctx,
        &c,
        "POST",
        "/api/membership-types",
        Some(new_type("strana", Some("tutti"))),
    )
    .await;
    assert_eq!(bad.body["error"]["code"], "membership.invalid");
    let listed = ok(call(&ctx, &c, "GET", "/api/membership-types", None).await);
    let rule_of = |code: &str| {
        listed
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["code"] == code)
            .unwrap()["guardian_signature_rule"]
            .clone()
    };
    assert_eq!(rule_of("uno"), "one", "la regola predefinita è un tutore");
    assert_eq!(rule_of("entrambi"), "both");

    let (kid, mom, dad, stranger) = family(&ctx, &c).await;
    let apply = |t: &str, signatures: Value| json!({"party_id": kid, "membership_type_id": t, "category": "ordinario", "signatures": signatures});
    let today = app::tenancy::today_offline();
    let approve = json!({"approve": true, "decided_on": today});

    // firma solo chi è tutore e può firmare
    let not_guardian = call(
        &ctx,
        &c,
        "POST",
        "/api/membership-applications",
        Some(apply(&types[0], json!([{"guardian_id": stranger}]))),
    )
    .await;
    assert_eq!(
        not_guardian.body["error"]["code"],
        "enrollment.signature_not_allowed"
    );

    // «servono entrambi»: con la sola mamma la domanda non si approva
    let both = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-applications",
        Some(apply(&types[0], json!([{"guardian_id": mom}]))),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let list = ok(call(&ctx, &c, "GET", "/api/membership-applications", None).await);
    let row = &list[0];
    assert_eq!(row["signatures"]["rule"], "both", "{list}");
    assert_eq!(row["signatures"]["complete"], false);
    assert_eq!(row["signatures"]["signed"][0]["guardian_id"], mom.as_str());
    assert_eq!(row["signatures"]["missing"][0]["id"], dad.as_str());
    let refused = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{both}/decision"),
        Some(approve.clone()),
    )
    .await;
    assert_eq!(
        refused.body["error"]["code"],
        "membership.signatures_missing"
    );
    // il papà firma allo sportello: la domanda si approva
    let signed = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{both}/signatures"),
        Some(json!({"guardian_id": dad})),
    )
    .await);
    assert_eq!(signed["complete"], true, "{signed}");
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{both}/decision"),
        Some(approve.clone()),
    )
    .await);
    // le firme restano nella tabella comune, una riga per tutore
    let tenant: Uuid = ctx.tenant(&ctx.a).await;
    let count: i64 = tenancy::run(tenant, async || {
        sql::query("select count(*) from guardian_signature where subject_table = 'membership_application' and subject_id = $1")
            .bind(Uuid::parse_str(&both).unwrap())
            .scalar_one()
            .await
    })
    .await
    .unwrap();
    assert_eq!(count, 2);

    // ora è socia della banda: le altre regole si provano sui tipi di un'altra entità
    let other = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/legal-entities",
        Some(json!({"code": "coro", "name": "Coro APS",
        "legal_form": "aps", "tax_code": "12345678903", "fiscal_year_start_month": 1})),
    )
    .await)["id"]
        .clone();
    let mut other_types = vec![];
    for (code, rule) in [("dich", Some("one_with_declaration")), ("uno", None)] {
        let mut t = new_type(code, rule);
        t["legal_entity_id"] = other.clone();
        other_types.push(
            ok(call(&ctx, &c, "POST", "/api/membership-types", Some(t)).await)["id"]
                .as_str()
                .unwrap()
                .to_owned(),
        );
    }

    // «basta un tutore» (predefinita): senza firme non si approva, con una sì
    let one = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-applications",
        Some(apply(&other_types[1], json!([]))),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let refused = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{one}/decision"),
        Some(approve.clone()),
    )
    .await;
    assert_eq!(
        refused.body["error"]["code"],
        "membership.signatures_missing"
    );
    let signed = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{one}/signatures"),
        Some(json!({"guardian_id": mom})),
    )
    .await);
    assert_eq!(signed["complete"], true, "{signed}");
    let reject = json!({"approve": false, "decided_on": today, "rejection_reason": "prova"});
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{one}/decision"),
        Some(reject.clone()),
    )
    .await);

    // «uno con dichiarazione»: la mamma senza dichiarazione non basta
    let undeclared = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-applications",
        Some(apply(&other_types[0], json!([{"guardian_id": mom}]))),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let refused = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{undeclared}/decision"),
        Some(approve.clone()),
    )
    .await;
    assert_eq!(
        refused.body["error"]["code"],
        "membership.signatures_missing"
    );
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{undeclared}/decision"),
        Some(reject),
    )
    .await);
    // con la dichiarazione che il papà è d'accordo basta la sua firma
    let declared = ok(call(
        &ctx,
        &c,
        "POST",
        "/api/membership-applications",
        Some(apply(
            &other_types[0],
            json!([{"guardian_id": mom, "declaration": true}]),
        )),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let list = ok(call(&ctx, &c, "GET", "/api/membership-applications", None).await);
    let row = list
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == declared.as_str())
        .unwrap();
    assert_eq!(row["signatures"]["complete"], true, "{row}");
    assert_eq!(row["signatures"]["signed"][0]["declaration"], true);
    ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/membership-applications/{declared}/decision"),
        Some(approve),
    )
    .await);
}

#[laravel::test]
async fn documento_emesso_visto_e_firmato_dal_portale(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    ok(call(&ctx, &c, "POST", "/api/document-templates", Some(json!({"code": "uscita", "kind": "letter",
        "name": "Autorizzazione all'uscita", "paper": "a4", "html": "<p>{{ person.first_name }}</p>",
        "guardian_signature_rule": "both"}))).await);
    let birth = (app::tenancy::today_offline() - Duration::days(365 * 10)).to_string();
    let kid = person(
        &ctx,
        &c,
        json!({"first_name": "Leo", "last_name": "Sole", "birth_date": birth}),
    )
    .await;
    let mom = person(
        &ctx,
        &c,
        json!({"first_name": "Ada", "last_name": "Sole",
        "birth_date": "1980-01-01", "email": "ada.sole@example.org"}),
    )
    .await;
    let dad = person(&ctx, &c, json!({"first_name": "Ugo", "last_name": "Sole"})).await;
    let other = person(
        &ctx,
        &c,
        json!({"first_name": "Eva", "last_name": "Neri",
        "birth_date": "1982-01-01", "email": "eva.neri@example.org"}),
    )
    .await;
    for g in [&mom, &dad] {
        ok(call(&ctx, &c, "POST", "/api/guardianships", Some(json!({"guardian_id": g, "ward_id": kid, "kind": "parent",
            "can_view": true, "can_enroll": true, "can_pay": true, "receives_communications": true, "can_sign": true}))).await);
    }
    let doc = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{kid}/issued-documents"),
        Some(json!({"code": "uscita"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();

    let ada = crate::portale::account_for(&ctx, &c, &mom, "ada.sole@example.org").await;
    let eva = crate::portale::account_for(&ctx, &c, &other, "eva.neri@example.org").await;
    let list = format!("/api/portal/people/{kid}/issued-documents");
    let (pdf, sign) = (
        format!("/api/issued-documents/{doc}/pdf"),
        format!("/api/portal/issued-documents/{doc}/signatures"),
    );

    // un'altra famiglia non vede né firma il documento
    assert_eq!(call(&ctx, &eva, "GET", &list, None).await.status, 404);
    assert_eq!(call(&ctx, &eva, "GET", &pdf, None).await.status, 404);
    assert_eq!(
        call(&ctx, &eva, "POST", &sign, Some(json!({})))
            .await
            .status,
        404
    );

    // la mamma lo vede, scarica il PDF e firma per sé
    let mine = ok(call(&ctx, &ada, "GET", &list, None).await);
    assert_eq!(mine[0]["id"], doc.as_str(), "{mine}");
    assert_eq!(
        mine[0]["signatures"]["missing"].as_array().unwrap().len(),
        2
    );
    assert_ne!(call(&ctx, &ada, "GET", &pdf, None).await.status, 404);
    assert_eq!(
        call(&ctx, &ada, "POST", &sign, Some(json!({})))
            .await
            .status,
        204
    );
    let after = ok(call(&ctx, &ada, "GET", &list, None).await);
    assert_eq!(
        after[0]["signatures"]["signed"][0]["guardian_id"],
        mom.as_str()
    );
    assert_eq!(after[0]["signatures"]["missing"][0]["id"], dad.as_str());
    assert_eq!(after[0]["signatures"]["complete"], false);

    // a un documento suo, senza tutela, non c'è firma da dare
    let own = ok(call(
        &ctx,
        &c,
        "POST",
        &format!("/api/persons/{mom}/issued-documents"),
        Some(json!({"code": "uscita"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let refused = call(
        &ctx,
        &ada,
        "POST",
        &format!("/api/portal/issued-documents/{own}/signatures"),
        Some(json!({})),
    )
    .await;
    assert_eq!(
        refused.body["error"]["code"],
        "enrollment.signature_not_allowed"
    );
}

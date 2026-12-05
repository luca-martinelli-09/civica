//! Organizzazioni e relazioni configurabili: delega al ritiro verso una persona, referente di
//! un'organizzazione; il tipo decide il destinatario.

use crate::common::{Ctx, login, send, setup};
use axum::http::StatusCode;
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

fn id(res: &crate::common::Resp) -> String {
    assert!(res.status.is_success(), "{}", res.body);
    res.body["id"].as_str().unwrap().to_owned()
}

#[laravel::test]
async fn deleghe_e_referenti(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let delega = id(&call(&ctx, &c, "POST", "/api/relation-types",
        Some(json!({"code": "delega-ritiro", "name": "Delega al ritiro", "target": "person", "requires_document": true, "active": true}))).await);
    let referente = id(&call(&ctx, &c, "POST", "/api/relation-types",
        Some(json!({"code": "referente", "name": "Referente", "target": "organization", "active": true}))).await);
    let comune = id(&call(&ctx, &c, "POST", "/api/organizations",
        Some(json!({"name": "Comune di Sona", "kind": "Comune", "tax_code": "00261400233", "sdi_code": "ufabcd"}))).await);
    let bimbo = id(&call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Leo", "last_name": "Riva"})),
    )
    .await);
    let nonno = id(&call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Aldo", "last_name": "Riva"})),
    )
    .await);
    let assessore = id(&call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Bea", "last_name": "Conti"})),
    )
    .await);

    let wrong = call(&ctx, &c, "POST", "/api/person-relations",
        Some(json!({"relation_type_id": delega, "person_id": bimbo, "related_organization_id": comune}))).await;
    assert_eq!(wrong.body["error"]["code"], "relation.target_mismatch");
    let rel = id(&call(&ctx, &c, "POST", "/api/person-relations",
        Some(json!({"relation_type_id": delega, "person_id": bimbo, "related_person_id": nonno, "note": "Martedì e giovedì"}))).await);
    id(&call(&ctx, &c, "POST", "/api/person-relations",
        Some(json!({"relation_type_id": referente, "person_id": assessore, "related_organization_id": comune}))).await);

    let mine = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{bimbo}/relations"),
        None,
    )
    .await;
    assert_eq!(
        (
            mine.body[0]["direction"].as_str(),
            mine.body[0]["other_name"].as_str()
        ),
        (Some("outgoing"), Some("Aldo Riva"))
    );
    let his = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{nonno}/relations"),
        None,
    )
    .await;
    assert_eq!(
        (
            his.body[0]["direction"].as_str(),
            his.body[0]["other_name"].as_str()
        ),
        (Some("incoming"), Some("Leo Riva"))
    );
    let org = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{assessore}/relations"),
        None,
    )
    .await;
    assert_eq!(org.body[0]["other_name"], "Comune di Sona");
    let found = call(&ctx, &c, "GET", "/api/organizations?q=sona", None).await;
    assert_eq!(found.body[0]["sdi_code"], "UFABCD");

    let res = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/person-relations/{rel}/end"),
        None,
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);

    // l'ente B non vede né usa le organizzazioni di A
    let b = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let other = send(
        &ctx.app,
        "GET",
        &ctx.b,
        "/api/organizations",
        Some(&b),
        None,
    )
    .await;
    assert_eq!(other.body.as_array().unwrap().len(), 0);
}

#[laravel::test]
async fn ruoli_e_relazioni_fra_organizzazioni(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let incarico = id(&call(&ctx, &c, "POST", "/api/relation-types",
        Some(json!({"code": "incarico", "name": "Incarico", "target": "organization", "active": true}))).await);
    let patrocina = id(&call(&ctx, &c, "POST", "/api/relation-types",
        Some(json!({"code": "patrocina", "name": "Patrocina", "target": "organization", "source": "organization", "active": true}))).await);
    let storto = call(&ctx, &c, "POST", "/api/relation-types",
        Some(json!({"code": "storto", "name": "Storto", "target": "person", "source": "organization", "active": true}))).await;
    assert_eq!(storto.body["error"]["code"], "relation.source_invalid");
    let comune = id(&call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Comune di Sona"})),
    )
    .await);
    let proloco = id(&call(
        &ctx,
        &c,
        "POST",
        "/api/organizations",
        Some(json!({"name": "Pro Loco"})),
    )
    .await);
    let bea = id(&call(
        &ctx,
        &c,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Bea", "last_name": "Conti"})),
    )
    .await);

    id(&call(&ctx, &c, "POST", "/api/person-relations",
        Some(json!({"relation_type_id": incarico, "person_id": bea, "related_organization_id": comune, "role": "Assessore allo sport"}))).await);
    let list = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/organizations/{comune}/relations"),
        None,
    )
    .await;
    assert!(list.status.is_success(), "{} {}", list.status, list.body);
    assert_eq!(
        (
            list.body[0]["other_name"].as_str(),
            list.body[0]["role"].as_str(),
            list.body[0]["direction"].as_str()
        ),
        (
            Some("Bea Conti"),
            Some("Assessore allo sport"),
            Some("incoming")
        )
    );
    let mine = call(
        &ctx,
        &c,
        "GET",
        &format!("/api/persons/{bea}/relations"),
        None,
    )
    .await;
    assert_eq!(mine.body[0]["role"], "Assessore allo sport");

    let rel = id(&call(&ctx, &c, "POST", "/api/organization-relations",
        Some(json!({"relation_type_id": patrocina, "organization_id": comune, "related_organization_id": proloco}))).await);
    let dir = |org: &str, other: &str| {
        let (ctx, c) = (&ctx, &c);
        let (org, other) = (org.to_owned(), other.to_owned());
        async move {
            let l = call(
                ctx,
                c,
                "GET",
                &format!("/api/organizations/{org}/relations"),
                None,
            )
            .await;
            l.body
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["other_name"] == other.as_str())
                .map(|r| r["direction"].as_str().unwrap().to_owned())
        }
    };
    assert_eq!(dir(&comune, "Pro Loco").await.as_deref(), Some("outgoing"));
    assert_eq!(
        dir(&proloco, "Comune di Sona").await.as_deref(),
        Some("incoming")
    );

    let wrong = call(&ctx, &c, "POST", "/api/organization-relations",
        Some(json!({"relation_type_id": incarico, "organization_id": comune, "related_organization_id": proloco}))).await;
    assert_eq!(wrong.body["error"]["code"], "relation.target_mismatch");
    let same = call(&ctx, &c, "POST", "/api/organization-relations",
        Some(json!({"relation_type_id": patrocina, "organization_id": comune, "related_organization_id": comune}))).await;
    assert_eq!(same.body["error"]["code"], "relation.target_mismatch");
    // un tipo che parte da un'organizzazione non lega una persona
    let from_person = call(&ctx, &c, "POST", "/api/person-relations",
        Some(json!({"relation_type_id": patrocina, "person_id": bea, "related_organization_id": proloco}))).await;
    assert_eq!(
        from_person.body["error"]["code"], "relation.target_mismatch",
        "{}",
        from_person.body
    );

    let res = call(
        &ctx,
        &c,
        "POST",
        &format!("/api/organization-relations/{rel}/end"),
        None,
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
}

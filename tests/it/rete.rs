//! Livello Rete: la capofila vede solo gli aggregati che l'ente aderente ha concesso, e non vede
//! più nulla quando li ritira o esce.

use crate::common::{login, setup};
use crate::offerte::{call, ok};
use app::models::{LegalEntity, Membership, Person};
use app::tenancy;
use laravel::model::create;
use laravel::time::civil::date;
use serde_json::json;
use uuid::Uuid;

#[laravel::test]
async fn la_rete_vede_solo_gli_aggregati_concessi(app: laravel::Application) {
    let ctx = setup(&app).await;
    let a = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let b = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let tenant_b: Uuid = ctx.tenant(&ctx.b).await;
    // due soci in corso e uno uscito nell'ente B
    tenancy::run(tenant_b, async || {
        let entity = create!(LegalEntity {
            code: "banda",
            name: "Banda",
            legal_form: "aps",
            tax_code: "01234567897",
        })
        .await?;
        for (n, ended) in [(1, false), (2, false), (3, true)] {
            let person =
                create!(Person::factory() { first_name: "Socio", last_name: format!("N{n}") })
                    .await?;
            create!(Membership {
                legal_entity_id: entity.id,
                person_id: person.id,
                member_number: n,
                category: "ordinario",
                admitted_on: date(2020, 1, 1),
                ended_on: ended.then(|| date(2024, 12, 31)),
                end_reason: ended.then_some("withdrawal"),
            })
            .await?;
        }
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    let get = |cookie: &str, slug: &str, path: &str| {
        let (ctx, cookie, slug, path) = (&ctx, cookie.to_owned(), slug.to_owned(), path.to_owned());
        async move {
            crate::common::send(&ctx.app, "GET", &slug, &path, Some(&cookie), None)
                .await
                .body
        }
    };
    assert!(
        get(&a, &ctx.a, "/api/network").await.is_null(),
        "nessuna rete"
    );
    let r = call(
        &ctx,
        &a,
        "POST",
        "/api/network/invitations",
        Some(json!({"slug": ctx.b})),
    )
    .await;
    assert_eq!(r.status, 400, "prima si apre la rete");
    let r = crate::common::send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/network",
        Some(&a),
        Some(json!({"name": "Bande del lago"})),
    )
    .await;
    assert_eq!(r.status, 204);
    ok(crate::common::send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/network/invitations",
        Some(&a),
        Some(json!({"slug": ctx.b})),
    )
    .await);
    let r = crate::common::send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/network/invitations",
        Some(&a),
        Some(json!({"slug": ctx.a})),
    )
    .await;
    assert_eq!(r.status, 400, "la capofila non si invita");

    // invitato ma non ancora aderente: nessun numero
    let net = get(&a, &ctx.a, "/api/network").await;
    assert_eq!(net["members"][0]["status"], "invited");
    assert!(net["members"][0]["aggregates"]["members"].is_null());

    let invites = get(&b, &ctx.b, "/api/network-memberships").await;
    assert_eq!(invites[0]["network_name"], "Bande del lago");
    let id = invites[0]["network_id"].as_str().unwrap().to_owned();
    let r = crate::common::send(
        &ctx.app,
        "PUT",
        &ctx.b,
        &format!("/api/network-memberships/{id}"),
        Some(&b),
        Some(json!({"shares": ["members", "bilancio"]})),
    )
    .await;
    assert_eq!(r.status, 400);
    ok(crate::common::send(
        &ctx.app,
        "PUT",
        &ctx.b,
        &format!("/api/network-memberships/{id}"),
        Some(&b),
        Some(json!({"shares": ["members"]})),
    )
    .await);
    let net = get(&a, &ctx.a, "/api/network").await;
    let row = &net["members"][0];
    assert_eq!(
        (
            row["status"].as_str(),
            row["aggregates"]["members"].as_i64()
        ),
        (Some("active"), Some(2)),
        "{net}"
    );
    assert!(
        row["aggregates"]["enrollments"].is_null() && row["aggregates"]["revenue_cents"].is_null(),
        "solo i soci"
    );
    assert_eq!(net["totals"]["members"], 2);

    // concede anche gli incassi, poi esce
    ok(crate::common::send(
        &ctx.app,
        "PUT",
        &ctx.b,
        &format!("/api/network-memberships/{id}"),
        Some(&b),
        Some(json!({"shares": ["members", "revenue"]})),
    )
    .await);
    assert_eq!(
        get(&a, &ctx.a, "/api/network").await["members"][0]["aggregates"]["revenue_cents"],
        0
    );
    ok(crate::common::send(
        &ctx.app,
        "DELETE",
        &ctx.b,
        &format!("/api/network-memberships/{id}"),
        Some(&b),
        None,
    )
    .await);
    let net = get(&a, &ctx.a, "/api/network").await;
    assert_eq!(net["members"][0]["status"], "left");
    assert!(
        net["members"][0]["aggregates"]["members"].is_null() && net["totals"]["members"].is_null()
    );
}

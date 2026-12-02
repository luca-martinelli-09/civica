//! Spazi con gerarchia: la palestra intera e le sue due metà non si sovrappongono, le due metà sì.

use crate::common::{login, setup};
use crate::offerte::{call, ok, structure};
use serde_json::{Value, json};

#[laravel::test]
async fn palestra_intera_e_due_meta(app: laravel::Application) {
    let ctx = setup(&app).await;
    let c = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let (unit, _) = structure(&ctx, &c).await;
    let space = |code: &str, parent: Option<&Value>| {
        let body = json!({"section_id": unit, "parent_space_id": parent, "code": code, "name": code, "capacity": 30});
        let (ctx, c) = (&ctx, c.clone());
        async move { ok(call(ctx, &c, "POST", "/api/spaces", Some(body)).await)["id"].clone() }
    };
    let gym = space("palestra", None).await;
    let half_a = space("meta-a", Some(&gym)).await;
    let half_b = space("meta-b", Some(&gym)).await;
    let close = |s: &Value, from: &str, to: &str| {
        let path = format!("/api/spaces/{}/closures", s.as_str().unwrap());
        let body = json!({"starts_at": from, "ends_at": to, "reason": "Torneo"});
        let (ctx, c) = (&ctx, c.clone());
        async move { call(ctx, &c, "POST", &path, Some(body)).await }
    };
    assert_eq!(
        close(&half_a, "2026-12-01T17:00:00Z", "2026-12-01T18:00:00Z")
            .await
            .status,
        201
    );
    assert_eq!(
        close(&half_b, "2026-12-01T17:00:00Z", "2026-12-01T18:00:00Z")
            .await
            .status,
        201,
        "le due metà insieme"
    );
    let busy = close(&gym, "2026-12-01T17:30:00Z", "2026-12-01T18:30:00Z").await;
    assert_eq!(
        busy.body["error"]["code"], "space.busy",
        "la palestra intera sopra una metà"
    );
    assert_eq!(
        close(&gym, "2026-12-01T19:00:00Z", "2026-12-01T20:00:00Z")
            .await
            .status,
        201
    );
    assert_eq!(
        close(&half_a, "2026-12-01T19:30:00Z", "2026-12-01T19:45:00Z")
            .await
            .body["error"]["code"],
        "space.busy",
        "una metà mentre la palestra intera è presa"
    );
    // le occupazioni della metà A mostrano anche quella che viene dalla palestra intera
    let seen = ok(call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/spaces/{}/occupations?from=2026-12-01T00:00:00Z&to=2026-12-02T00:00:00Z",
            half_a.as_str().unwrap()
        ),
        None,
    )
    .await);
    let origins: Vec<&str> = seen
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["origin_space_name"].as_str().unwrap())
        .collect();
    assert_eq!(origins, ["meta-a", "palestra"]);
    // e quelle della palestra intera comprendono le chiusure delle metà, una volta sola
    let whole = ok(call(
        &ctx,
        &c,
        "GET",
        &format!(
            "/api/spaces/{}/occupations?from=2026-12-01T00:00:00Z&to=2026-12-02T00:00:00Z",
            gym.as_str().unwrap()
        ),
        None,
    )
    .await);
    let origins: Vec<&str> = whole
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["origin_space_name"].as_str().unwrap())
        .collect();
    assert_eq!(origins, ["meta-a", "meta-b", "palestra"]);
    // tolta la chiusura della palestra, la metà si libera
    let gym_closure = seen[1]["source_id"].as_str().unwrap().to_owned();
    assert_eq!(
        call(
            &ctx,
            &c,
            "DELETE",
            &format!("/api/space-closures/{gym_closure}"),
            None
        )
        .await
        .status,
        204
    );
    assert_eq!(
        close(&half_a, "2026-12-01T19:30:00Z", "2026-12-01T19:45:00Z")
            .await
            .status,
        201
    );
    // una palestra non sta dentro una sua metà
    let cycle = call(&ctx, &c, "PUT", &format!("/api/spaces/{}", gym.as_str().unwrap()),
        Some(json!({"section_id": unit, "parent_space_id": half_a, "code": "palestra", "name": "palestra"}))).await;
    assert_eq!(cycle.body["error"]["code"], "space.invalid");

    // nel file di configurazione la palestra viene prima delle sue metà, che la richiamano
    let yaml =
        String::from_utf8(call(&ctx, &c, "GET", "/api/config/export", None).await.raw).unwrap();
    let at = |code: &str| yaml.find(&format!("code: {code}")).unwrap();
    assert!(
        at("palestra") < at("meta-a") && yaml.contains("parent: palestra"),
        "{yaml}"
    );
}

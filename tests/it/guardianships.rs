//! Tutele: creazione con i permessi del tutore, limitazioni, chiusura, niente doppioni né
//! tutele fra enti diversi.

use crate::common::{Ctx, login, send, setup};
use axum::http::StatusCode;
use serde_json::{Value, json};

async fn person(ctx: &Ctx, slug: &str, cookie: &str, first: &str, last: &str) -> String {
    let res = send(
        &ctx.app,
        "POST",
        slug,
        "/api/persons",
        Some(cookie),
        Some(json!({"first_name": first, "last_name": last})),
    )
    .await;
    res.body["id"].as_str().unwrap().to_owned()
}

fn rights() -> Value {
    json!({"kind": "parent", "can_view": true, "can_enroll": true, "can_pay": true,
           "receives_communications": true, "can_sign": true})
}

fn link(guardian: &str, ward: &str) -> Value {
    let mut body = rights();
    body["guardian_id"] = guardian.into();
    body["ward_id"] = ward.into();
    body
}

#[laravel::test]
async fn tutele_di_una_famiglia(app: laravel::Application) {
    let ctx = setup(&app).await;
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let c = Some(cookie.as_str());
    let mamma = person(&ctx, &ctx.a, &cookie, "Paola", "Verdi").await;
    let papa = person(&ctx, &ctx.a, &cookie, "Marco", "Neri").await;
    let figlio = person(&ctx, &ctx.a, &cookie, "Leo", "Neri").await;
    let figlia = person(&ctx, &ctx.a, &cookie, "Ada", "Neri").await;

    for (g, w) in [(&mamma, &figlio), (&mamma, &figlia), (&papa, &figlio)] {
        let res = send(
            &ctx.app,
            "POST",
            &ctx.a,
            "/api/guardianships",
            c,
            Some(link(g, w)),
        )
        .await;
        assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    }
    let again = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/guardianships",
        c,
        Some(link(&mamma, &figlio)),
    )
    .await;
    assert_eq!(again.body["error"]["code"], "guardianship.exists");
    let me = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/guardianships",
        c,
        Some(link(&mamma, &mamma)),
    )
    .await;
    assert_eq!(me.body["error"]["code"], "guardianship.self");

    let family = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!("/api/persons/{mamma}/family"),
        c,
        None,
    )
    .await;
    assert_eq!(family.body["wards"].as_array().unwrap().len(), 2);
    let family = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!("/api/persons/{figlio}/family"),
        c,
        None,
    )
    .await;
    let guardians = family.body["guardians"].as_array().unwrap();
    assert_eq!(guardians.len(), 2);
    let papa_link = guardians
        .iter()
        .find(|g| g["person_id"] == papa.as_str())
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();

    // limitazione del giudice: niente firma né comunicazioni
    let mut limited = rights();
    limited["can_sign"] = false.into();
    limited["receives_communications"] = false.into();
    limited["restriction_note"] = "Provvedimento del 3/10".into();
    let res = send(
        &ctx.app,
        "PUT",
        &ctx.a,
        &format!("/api/guardianships/{papa_link}"),
        c,
        Some(limited),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);

    let res = send(
        &ctx.app,
        "POST",
        &ctx.a,
        &format!("/api/guardianships/{papa_link}/ending"),
        c,
        Some(json!({"end_reason": "restriction"})),
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let family = send(
        &ctx.app,
        "GET",
        &ctx.a,
        &format!("/api/persons/{figlio}/family"),
        c,
        None,
    )
    .await;
    let ended = &family.body["guardians"][1];
    assert_eq!(
        (
            ended["person_id"].as_str(),
            ended["end_reason"].as_str(),
            ended["can_sign"].as_bool()
        ),
        (Some(papa.as_str()), Some("restriction"), Some(false)),
        "la tutela chiusa resta, dopo quelle in corso"
    );
    // una tutela chiusa non si modifica né si richiude
    let res = send(
        &ctx.app,
        "POST",
        &ctx.a,
        &format!("/api/guardianships/{papa_link}/ending"),
        c,
        Some(json!({"end_reason": "other"})),
    )
    .await;
    assert_eq!(res.status, StatusCode::NOT_FOUND);
    // chiusa, se ne può aprire una nuova
    let res = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/guardianships",
        c,
        Some(link(&papa, &figlio)),
    )
    .await;
    assert_eq!(res.status, StatusCode::CREATED);

    // l'ente B non collega persone di A
    let bruno = login(&ctx.app, &ctx.b, "bruno@example.org", "password-di-b")
        .await
        .session_cookie
        .unwrap();
    let b_person = person(&ctx, &ctx.b, &bruno, "Bea", "Bianchi").await;
    let res = send(
        &ctx.app,
        "POST",
        &ctx.b,
        "/api/guardianships",
        Some(&bruno),
        Some(link(&b_person, &figlio)),
    )
    .await;
    assert_eq!(res.status, StatusCode::NOT_FOUND);
    let res = send(
        &ctx.app,
        "GET",
        &ctx.b,
        &format!("/api/persons/{figlio}/family"),
        Some(&bruno),
        None,
    )
    .await;
    // la persona dell'altro ente per B non c'è
    assert_eq!(res.status, StatusCode::NOT_FOUND);
}

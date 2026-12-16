//! La famiglia si registra dal portale: la mamma si iscrive da sola (solo se l'ente lo consente),
//! sceglie la password dal link, aggiunge il figlio e invita il papà, che dal suo link ritrova il
//! figlio. Chi ha già un account riceve un link di accesso, e un figlio già in anagrafica non si
//! collega da qui.

use crate::common::{Ctx, login, send, setup};
use crate::offerte::{call, ok};
use app::models::Guardianship;
use app::sql::{self, Fetch as _};
use app::tenancy;
use laravel::db::values;
use serde_json::{Value, json};
use uuid::Uuid;

/// L'ultimo link segreto mandato a questa email, se c'è.
pub(crate) async fn last_link(ctx: &Ctx, email: &str) -> Option<String> {
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    let payload = tenancy::run(tenant, async || {
        let payload: Option<Value> = sql::query(
            "select payload from message where recipient = $1 order by queued_at desc limit 1",
        )
        .bind(email)
        .scalar_optional()
        .await?;
        Ok::<_, laravel::Error>(payload)
    })
    .await
    .unwrap();
    payload.and_then(|p| p["secret_link"].as_str().map(str::to_owned))
}

/// Sceglie la password dal link dell'invito e restituisce il cookie della sessione.
pub(crate) async fn accept(ctx: &Ctx, link: &str) -> String {
    let token = link.split("token=").nth(1).unwrap();
    send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/auth/invitation/acceptance",
        None,
        Some(json!({"token": token, "password": "password-di-famiglia"})),
    )
    .await
    .session_cookie
    .unwrap()
}

#[laravel::test]
async fn la_famiglia_si_registra_da_sola(app: laravel::Application) {
    let ctx = setup(&app).await;
    let admin = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let signup = |first: &str, email: &str| {
        send(
            &ctx.app,
            "POST",
            &ctx.a,
            "/api/public/family-signup",
            None,
            Some(json!({"first_name": first, "last_name": "Rinaldi", "email": email})),
        )
    };

    // spenta: l'ente non accetta registrazioni
    assert_eq!(signup("Giulia", "giulia@example.org").await.status, 404);
    let site = send(&ctx.app, "GET", &ctx.a, "/api/site", None, None).await;
    assert_eq!(site.body["family_signup"], false);
    let r = call(
        &ctx,
        &admin,
        "PUT",
        "/api/tenant/family-signup",
        Some(json!({"enabled": true})),
    )
    .await;
    assert_eq!(r.status, 204, "{}", r.body);
    // gli step con gli altri dati sono in `registrazione`
    let field = |name: &str| json!({"type": "field", "field": name, "required": true});
    let only_who = json!({"steps": [{"id": "a", "title": "Chi sei",
        "items": [field("first_name"), field("last_name"), field("email")]}]});
    ok(call(
        &ctx,
        &admin,
        "PUT",
        "/api/tenant/family-signup/flow",
        Some(json!({"flow": only_who})),
    )
    .await);
    assert_eq!(
        send(&ctx.app, "GET", &ctx.a, "/api/site", None, None)
            .await
            .body["family_signup"],
        true
    );

    assert_eq!(
        signup("Giulia", "non-una-email").await.body["error"]["code"],
        "person.email_invalid"
    );
    assert_eq!(signup("Giulia", "giulia@example.org").await.status, 204);
    let giulia = accept(&ctx, &last_link(&ctx, "giulia@example.org").await.unwrap()).await;
    let me = ok(call(&ctx, &giulia, "GET", "/api/me", None).await);
    assert_eq!(
        me["roles"],
        json!([]),
        "una famiglia, non la segreteria: {me}"
    );

    // una seconda registrazione con la stessa email: link di accesso, nessuna persona in più
    assert_eq!(signup("Giulia", "giulia@example.org").await.status, 204);
    let link = last_link(&ctx, "giulia@example.org").await.unwrap();
    assert!(link.contains("/accesso?token="), "{link}");
    let rinaldi = ok(call(&ctx, &admin, "GET", "/api/persons?q=Rinaldi", None).await);
    assert_eq!(rinaldi["items"].as_array().unwrap().len(), 1, "{rinaldi}");

    // il figlio: solo minorenne
    let child = |first: &str, born: &str| json!({"first_name": first, "last_name": "Rinaldi", "birth_date": born});
    let r = call(
        &ctx,
        &giulia,
        "POST",
        "/api/portal/children",
        Some(child("Leo", "1990-01-01")),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "family.not_minor");
    let leo = ok(call(
        &ctx,
        &giulia,
        "POST",
        "/api/portal/children",
        Some(child("Leo", "2016-05-10")),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let family = ok(call(&ctx, &giulia, "GET", "/api/portal/family", None).await);
    let leo_in = family
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == leo.as_str())
        .unwrap();
    assert_eq!(
        (leo_in["relation"].as_str(), leo_in["can_enroll"].as_bool()),
        (Some("ward"), Some(true))
    );

    // un figlio già in anagrafica (stesso codice fiscale) lo collega la segreteria
    ok(call(
        &ctx,
        &admin,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Mia", "last_name": "Rossi",
        "tax_code": "RSSMIA15A41H501V"})),
    )
    .await);
    let r = call(
        &ctx,
        &giulia,
        "POST",
        "/api/portal/children",
        Some(json!({"first_name": "Mia",
        "last_name": "Rossi", "birth_date": "2015-01-01", "tax_code": "RSSMIA15A41H501V"})),
    )
    .await;
    assert_eq!(
        r.body["error"]["code"], "person.tax_code_taken",
        "{}",
        r.body
    );

    // il papà: invitato dalla mamma, entra e trova il figlio
    let invite =
        json!({"first_name": "Paolo", "last_name": "Rinaldi", "email": "paolo@example.org"});
    let r = call(
        &ctx,
        &giulia,
        "POST",
        &format!("/api/portal/people/{leo}/guardians"),
        Some(invite.clone()),
    )
    .await;
    assert_eq!(r.status, 201, "{}", r.body);
    let r = call(
        &ctx,
        &giulia,
        "POST",
        &format!("/api/portal/people/{leo}/guardians"),
        Some(invite.clone()),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "guardianship.exists");
    let paolo = accept(&ctx, &last_link(&ctx, "paolo@example.org").await.unwrap()).await;
    let family = ok(call(&ctx, &paolo, "GET", "/api/portal/family", None).await);
    assert!(
        family
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == leo.as_str()),
        "{family}"
    );

    // chi non è tutore non invita nessuno, nemmeno per sé
    let me_paolo = family
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["relation"] == "self")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = call(
        &ctx,
        &paolo,
        "POST",
        &format!("/api/portal/people/{me_paolo}/guardians"),
        Some(invite),
    )
    .await;
    assert_eq!(r.status, 404, "{}", r.body);
    let stranger = ok(call(
        &ctx,
        &admin,
        "POST",
        "/api/persons",
        Some(json!({"first_name": "Ugo", "last_name": "Neri"})),
    )
    .await)["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = call(
        &ctx,
        &giulia,
        "POST",
        &format!("/api/portal/people/{stranger}/guardians"),
        Some(json!({"first_name": "X", "last_name": "Y", "email": "x@example.org"})),
    )
    .await;
    assert_eq!(r.status, 404, "solo i propri figli");

    // con una tutela limitata (la segreteria toglie la firma) non si creano tutori con tutti i permessi
    let tenant: uuid::Uuid = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        Guardianship::query()
            .filter(
                Guardianship::guardian_id.eq(me_paolo.parse::<Uuid>().unwrap())
                    & Guardianship::ward_id.eq(leo.parse::<Uuid>().unwrap()),
            )
            .update_values(values! { can_sign: false })
            .await?;
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
    let r = call(
        &ctx,
        &paolo,
        "POST",
        &format!("/api/portal/people/{leo}/guardians"),
        Some(json!({"first_name": "Nonno", "last_name": "Rinaldi", "email": "nonno@example.org"})),
    )
    .await;
    assert_eq!(r.status, 403, "{}", r.body);

    // dal portale al massimo 10 figli con la tutela in corso: Leo e altri nove, poi la segreteria
    for first in [
        "Ada", "Bea", "Carlo", "Dario", "Elio", "Fede", "Gino", "Ida", "Luca",
    ] {
        ok(call(
            &ctx,
            &giulia,
            "POST",
            "/api/portal/children",
            Some(child(first, "2016-05-10")),
        )
        .await);
    }
    let r = call(
        &ctx,
        &giulia,
        "POST",
        "/api/portal/children",
        Some(child("Nora", "2016-05-10")),
    )
    .await;
    assert_eq!(r.body["error"]["code"], "family.too_many_children");
}

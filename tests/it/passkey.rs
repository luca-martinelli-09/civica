//! Passkey: creazione, accesso senza password, una sfida vale una volta, niente passaggi fra enti.
//! L'autenticatore è software (webauthn-authenticator-rs), come un telefono o una chiave USB.

use crate::common::{Ctx, login, send, setup_with};
use axum::http::StatusCode;
use serde_json::{Value, json};
use webauthn_authenticator_rs::WebauthnAuthenticator;
use webauthn_authenticator_rs::softpasskey::SoftPasskey;
use webauthn_rs::prelude::{PublicKeyCredential, Url};

/// In https: l'autenticatore software accetta http solo per `localhost` esatto.
pub(crate) fn origin(slug: &str) -> Url {
    Url::parse(&format!("https://{slug}.localhost:5173")).unwrap()
}

/// Crea una passkey per l'account della sessione: l'autenticatore che la conserva, l'id della
/// passkey nell'API e l'identificativo della credenziale.
async fn register(ctx: &Ctx, slug: &str, cookie: &str) -> (SoftPasskey, String, Value) {
    let res = send(
        &ctx.app,
        "POST",
        slug,
        "/api/auth/passkeys/register/challenge",
        Some(cookie),
        None,
    )
    .await;
    assert_eq!(res.status, StatusCode::OK);
    let mut options = res.body["options"].clone();
    assert_eq!(
        options["publicKey"]["authenticatorSelection"]["residentKey"],
        "required"
    );
    // l'autenticatore software non conserva passkey individuabili: l'accesso gli indica quale usare
    options["publicKey"]["authenticatorSelection"]["requireResidentKey"] = false.into();
    let mut authenticator = SoftPasskey::new(true);
    let credential = authenticator
        .do_registration(origin(slug), serde_json::from_value(options).unwrap())
        .unwrap();
    let res = send(
        &ctx.app,
        "POST",
        slug,
        "/api/auth/passkeys/register/finish",
        Some(cookie),
        Some(json!({"ceremony_id": res.body["ceremony_id"], "name": "Telefono", "credential": credential})),
    )
    .await;
    assert_eq!(res.status, StatusCode::CREATED, "{}", res.body);
    let id = res.body["id"].as_str().unwrap().to_owned();
    (authenticator, id, json!(credential.id))
}

/// Firma la sfida di accesso dell'ente come farebbe il browser con una passkey individuabile.
async fn sign_in(
    ctx: &Ctx,
    slug: &str,
    authenticator: &mut SoftPasskey,
    account_id: &str,
    credential_id: &Value,
) -> (String, PublicKeyCredential) {
    let res = send(
        &ctx.app,
        "POST",
        slug,
        "/api/auth/passkeys/login/challenge",
        None,
        None,
    )
    .await;
    assert_eq!(res.status, StatusCode::OK);
    let mut options = res.body["options"].clone();
    options["publicKey"]["allowCredentials"] = json!([{"type": "public-key", "id": credential_id}]);
    let mut credential = authenticator
        .do_authentication(origin(slug), serde_json::from_value(options).unwrap())
        .unwrap();
    // il browser restituisce l'account a cui appartiene la passkey (user handle)
    let account = uuid::Uuid::parse_str(account_id).unwrap();
    credential.response.user_handle = Some(account.as_bytes().to_vec());
    (
        res.body["ceremony_id"].as_str().unwrap().to_owned(),
        credential,
    )
}

async fn finish(
    ctx: &Ctx,
    slug: &str,
    ceremony: &str,
    credential: &PublicKeyCredential,
) -> crate::common::Resp {
    send(
        &ctx.app,
        "POST",
        slug,
        "/api/auth/passkeys/login/finish",
        None,
        Some(json!({"ceremony_id": ceremony, "credential": credential})),
    )
    .await
}

#[laravel::test]
async fn accesso_con_passkey(app: laravel::Application) {
    let ctx = setup_with(&app, true).await;
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let me = send(&ctx.app, "GET", &ctx.a, "/api/me", Some(&cookie), None).await;
    let account_id = me.body["account_id"].as_str().unwrap().to_owned();

    let (mut authenticator, passkey_id, credential_id) = register(&ctx, &ctx.a, &cookie).await;
    let list = send(
        &ctx.app,
        "GET",
        &ctx.a,
        "/api/auth/passkeys",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(list.body.as_array().unwrap().len(), 1);
    assert_eq!(list.body[0]["name"], "Telefono");

    let (ceremony, credential) = sign_in(
        &ctx,
        &ctx.a,
        &mut authenticator,
        &account_id,
        &credential_id,
    )
    .await;
    let res = finish(&ctx, &ctx.a, &ceremony, &credential).await;
    assert_eq!(res.status, StatusCode::NO_CONTENT, "{}", res.body);
    let session = res.session_cookie.expect("sessione aperta dalla passkey");
    let me = send(&ctx.app, "GET", &ctx.a, "/api/me", Some(&session), None).await;
    assert_eq!(me.body["account_id"], account_id.as_str());

    // la stessa sfida non vale una seconda volta
    let res = finish(&ctx, &ctx.a, &ceremony, &credential).await;
    assert_eq!(res.body["error"]["code"], "auth.passkey_failed");

    // la passkey dell'ente A non apre l'ente B, nemmeno con la sfida di B
    let (ceremony, credential) = sign_in(
        &ctx,
        &ctx.b,
        &mut authenticator,
        &account_id,
        &credential_id,
    )
    .await;
    let res = finish(&ctx, &ctx.b, &ceremony, &credential).await;
    assert_eq!(res.status, StatusCode::BAD_REQUEST);
    crate::common::assert_guest(&ctx, &ctx.b, res.session_cookie.as_deref()).await;

    // si rinomina
    let path = format!("/api/auth/passkeys/{passkey_id}");
    let name = Some(json!({"name": "Portatile"}));
    let res = send(&ctx.app, "PUT", &ctx.a, &path, Some(&cookie), name).await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let path = "/api/auth/passkeys";
    let list = send(&ctx.app, "GET", &ctx.a, path, Some(&cookie), None).await;
    assert_eq!(list.body[0]["name"], "Portatile");

    // rimossa, non apre più nulla
    let res = send(
        &ctx.app,
        "DELETE",
        &ctx.a,
        &format!("/api/auth/passkeys/{passkey_id}"),
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(res.status, StatusCode::NO_CONTENT);
    let (ceremony, credential) = sign_in(
        &ctx,
        &ctx.a,
        &mut authenticator,
        &account_id,
        &credential_id,
    )
    .await;
    assert_eq!(
        finish(&ctx, &ctx.a, &ceremony, &credential).await.status,
        StatusCode::BAD_REQUEST
    );
}

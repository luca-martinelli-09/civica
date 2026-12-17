//! Passkey degli operatori della console: creazione, accesso senza password né codice, nome,
//! rimozione; si tolgono azzerando la verifica e chi è disattivato non entra.

use crate::common::{Ctx, login, send, setup_with};
use crate::console::{console_call, new_operator};
use crate::console_tenants::{PASSWORD, actions, operator};
use crate::passkey::origin;
use serde_json::{Value, json};
use uuid::Uuid;
use webauthn_authenticator_rs::WebauthnAuthenticator;
use webauthn_authenticator_rs::softpasskey::SoftPasskey;

async fn register(ctx: &Ctx, psid: &str) -> (SoftPasskey, String, Value) {
    let (status, body, _) = console_call(
        ctx,
        "POST",
        "/api/platform/passkeys/register/challenge",
        Some(psid),
        None,
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let mut options = body["options"].clone();
    // l'autenticatore software non conserva passkey individuabili: l'accesso gli indica quale usare
    options["publicKey"]["authenticatorSelection"]["requireResidentKey"] = false.into();
    let mut authenticator = SoftPasskey::new(true);
    let credential = authenticator
        .do_registration(origin(&ctx.a), serde_json::from_value(options).unwrap())
        .unwrap();
    let (status, created, _) = console_call(
        ctx,
        "POST",
        "/api/platform/passkeys/register/finish",
        Some(psid),
        Some(json!({"ceremony_id": body["ceremony_id"], "name": "Telefono", "credential": credential})),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    (
        authenticator,
        created["id"].as_str().unwrap().to_owned(),
        json!(credential.id),
    )
}

/// Il corpo firmato per chiudere l'accesso.
async fn signed(
    ctx: &Ctx,
    authenticator: &mut SoftPasskey,
    operator: Uuid,
    credential_id: &Value,
) -> Value {
    let (status, body, _) = console_call(
        ctx,
        "POST",
        "/api/platform/passkeys/login/challenge",
        None,
        None,
    )
    .await;
    assert_eq!(status, 200, "{body}");
    let mut options = body["options"].clone();
    options["publicKey"]["allowCredentials"] = json!([{"type": "public-key", "id": credential_id}]);
    let mut credential = authenticator
        .do_authentication(origin(&ctx.a), serde_json::from_value(options).unwrap())
        .unwrap();
    credential.response.user_handle = Some(operator.as_bytes().to_vec());
    json!({"ceremony_id": body["ceremony_id"], "credential": credential})
}

async fn finish(ctx: &Ctx, body: &Value) -> (u16, Value, Option<String>) {
    console_call(
        ctx,
        "POST",
        "/api/platform/passkeys/login/finish",
        None,
        Some(body.clone()),
    )
    .await
}

async fn operator_id(ctx: &Ctx, psid: &str) -> Uuid {
    let (_, profile, _) = console_call(ctx, "GET", "/api/platform/profile", Some(psid), None).await;
    profile["id"].as_str().unwrap().parse().unwrap()
}

#[laravel::test]
async fn accesso_alla_console_con_passkey(app: laravel::Application) {
    let ctx = setup_with(&app, true).await;
    let (email, psid, _) = operator(&ctx).await;
    let id = operator_id(&ctx, &psid).await;
    let (mut authenticator, passkey, credential_id) = register(&ctx, &psid).await;

    // la firma apre subito una sessione completa, senza il codice dell'app
    let body = signed(&ctx, &mut authenticator, id, &credential_id).await;
    let (status, res, cookie) = finish(&ctx, &body).await;
    assert_eq!(status, 204, "{res}");
    let (status, me, _) =
        console_call(&ctx, "GET", "/api/platform/me", cookie.as_deref(), None).await;
    assert_eq!((status, me["stage"].as_str()), (200, Some("active")));

    // la stessa sfida non vale una seconda volta
    let (status, res, _) = finish(&ctx, &body).await;
    assert_eq!(
        (status, res["error"]["code"].as_str()),
        (400, Some("auth.passkey_failed"))
    );

    // un altro operatore non la vede, non la rinomina e non la toglie
    let (_, other, _) = operator(&ctx).await;
    let path = format!("/api/platform/passkeys/{passkey}");
    let rename = || Some(json!({"name": " Portatile "}));
    let (_, list, _) =
        console_call(&ctx, "GET", "/api/platform/passkeys", Some(&other), None).await;
    assert_eq!(list, json!([]));
    assert_eq!(
        console_call(&ctx, "PUT", &path, Some(&other), rename())
            .await
            .0,
        404
    );
    assert_eq!(
        console_call(&ctx, "DELETE", &path, Some(&other), None)
            .await
            .0,
        404
    );

    assert_eq!(
        console_call(&ctx, "PUT", &path, Some(&psid), rename())
            .await
            .0,
        204
    );
    let (_, list, _) = console_call(&ctx, "GET", "/api/platform/passkeys", Some(&psid), None).await;
    assert_eq!(list[0]["name"], "Portatile");
    assert!(list[0]["last_used_at"].is_string());

    assert_eq!(
        console_call(&ctx, "DELETE", &path, Some(&psid), None)
            .await
            .0,
        204
    );
    let body = signed(&ctx, &mut authenticator, id, &credential_id).await;
    assert_eq!(finish(&ctx, &body).await.0, 400);
    assert_eq!(
        actions(&ctx, &email).await,
        [
            "profile.passkey_create",
            "profile.passkey_update",
            "profile.passkey_delete"
        ]
    );
}

#[laravel::test]
async fn passkey_di_chi_e_disattivato_o_azzerato(app: laravel::Application) {
    let ctx = setup_with(&app, true).await;
    let (_, admin, _) = operator(&ctx).await;
    let (_, psid, _) = operator(&ctx).await;
    let id = operator_id(&ctx, &psid).await;
    let (mut authenticator, _, credential_id) = register(&ctx, &psid).await;
    let status = |active: bool| {
        let (ctx, admin) = (&ctx, &admin);
        async move {
            console_call(
                ctx,
                "POST",
                &format!("/api/platform/operators/{id}/status"),
                Some(admin),
                Some(json!({ "active": active })),
            )
            .await
            .0
        }
    };

    assert_eq!(status(false).await, 204);
    let body = signed(&ctx, &mut authenticator, id, &credential_id).await;
    assert_eq!(finish(&ctx, &body).await.0, 400);
    assert_eq!(status(true).await, 204);
    let body = signed(&ctx, &mut authenticator, id, &credential_id).await;
    assert_eq!(finish(&ctx, &body).await.0, 204);

    // telefono perso: azzerare la verifica toglie anche le passkey
    let reset = format!("/api/platform/operators/{id}/2fa-reset");
    assert_eq!(
        console_call(&ctx, "POST", &reset, Some(&admin), None)
            .await
            .0,
        204
    );
    let body = signed(&ctx, &mut authenticator, id, &credential_id).await;
    assert_eq!(finish(&ctx, &body).await.0, 400);
}

#[laravel::test]
async fn senza_sessione_completa_niente_passkey(app: laravel::Application) {
    let ctx = setup_with(&app, true).await;
    // l'account di un ente non entra nelle passkey della console
    let cookie = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let path = "/api/platform/passkeys/register/challenge";
    let res = send(&ctx.app, "POST", &ctx.a, path, Some(&cookie), None).await;
    assert_eq!(res.status, 401);

    // nemmeno l'operatore che deve ancora attivare la verifica in due passaggi
    let email = new_operator(&ctx, PASSWORD).await;
    let credentials = json!({"email": email, "password": PASSWORD});
    let (_, _, psid) =
        console_call(&ctx, "POST", "/api/platform/login", None, Some(credentials)).await;
    assert_eq!(
        console_call(&ctx, "POST", path, psid.as_deref(), None)
            .await
            .0,
        403
    );
}

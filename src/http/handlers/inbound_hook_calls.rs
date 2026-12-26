//! La chiamata del dispositivo a un webhook in entrata: per ora fa passare una prenotazione da una
//! lista d'ingresso. Il dispositivo manda il codice letto (`?code=` o nel corpo) e la risposta
//! dice se può entrare, con lo stato HTTP che un lettore sa interpretare (200 entra, 409 già
//! entrata, 404 sconosciuta, 422 non valida qui).

use crate::http::Query;
use laravel::db::{self, col, values};
use laravel::http::{IntoResponse as _, Json, Response};
use laravel::prelude::{Params, StatusCode};

use crate::error::AppError;
use crate::http::handlers::inbound_hooks::hash;
use crate::models;
use crate::tenancy::Tenant;

#[laravel::query]
#[derive(utoipa::IntoParams, utoipa::ToSchema)]
#[into_params(parameter_in = Query)]
pub struct HookCall {
    /// Il codice letto dal dispositivo (o il link della prenotazione).
    #[param(nullable)]
    pub code: Option<String>,
}

/// Lo stato HTTP dell'esito, per i lettori che guardano solo quello.
fn status_of(result: &str) -> StatusCode {
    match result {
        "ok" => StatusCode::OK,
        "already" => StatusCode::CONFLICT,
        "unknown" => StatusCode::NOT_FOUND,
        _ => StatusCode::UNPROCESSABLE_ENTITY,
    }
}

async fn run(tenant: &Tenant, token: &str, code: Option<String>) -> laravel::Result<Response> {
    // anche la chiamata `GET` registra un ingresso
    if tenant.read_only {
        return Err(AppError::TenantReadOnly.into());
    }
    let hook = models::InboundHook::query()
        .filter(models::InboundHook::token_hash.eq(hash(token)))
        .filter(models::InboundHook::active.eq(true) & models::InboundHook::action.eq("checkin"))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let (id, list) = (hook.id, hook.checkin_list_id);
    let code = code
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty())
        .ok_or_else(|| AppError::WebhookInvalid("manca il codice letto".into()))?;
    let list = list.ok_or(AppError::NotFound)?;
    let out = crate::actions::checkin::scan(list, &code, None, None).await?;
    models::InboundHook::query()
        .filter(models::InboundHook::id.eq(id))
        .update_values(values! { last_used_at: db::raw!("now()"), uses: col("uses") + 1 })
        .await?;
    Ok((status_of(&out.result), Json(out)).into_response())
}

/// Il dispositivo chiama il link col codice letto: `GET /api/hooks/<segreto>?code=…`. Senza
/// accesso: il segreto è il link.
#[utoipa::path(get, path = "/hooks/{token}", tag = "public", params(("token" = String, Path), HookCall),
    responses((status = 200, body = crate::actions::checkin::ScanResult, description = "Può entrare"),
              (status = 409, body = crate::actions::checkin::ScanResult, description = "Già entrata"),
              (status = 404, description = "Codice o link sconosciuto"),
              (status = 422, body = crate::actions::checkin::ScanResult, description = "Non valida qui o oggi")))]
pub async fn show(
    tenant: Tenant,
    Params(token): Params<String>,
    Query(q): Query<HookCall>,
) -> laravel::Result<Response> {
    run(&tenant, &token, q.code).await
}

/// Come la chiamata `GET`, col codice nel corpo: JSON `{"code": "…"}` o il testo letto così com'è.
#[utoipa::path(post, path = "/hooks/{token}", tag = "public", params(("token" = String, Path), HookCall),
    request_body(content = String, description = "JSON `{\"code\": \"…\"}` o il codice come testo"),
    responses((status = 200, body = crate::actions::checkin::ScanResult), (status = 409, body = crate::actions::checkin::ScanResult),
              (status = 404, description = "Codice o link sconosciuto"), (status = 422, body = crate::actions::checkin::ScanResult)))]
pub async fn store(
    tenant: Tenant,
    Params(token): Params<String>,
    Query(q): Query<HookCall>,
    body: String,
) -> laravel::Result<Response> {
    let code = q.code.or_else(|| {
        serde_json::from_str::<HookCall>(&body)
            .ok()
            .and_then(|c| c.code)
            .or_else(|| Some(body.trim().to_owned()))
    });
    run(&tenant, &token, code).await
}

//! Collegamento di un'entità a Stripe Connect (onboarding).

use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use laravel::db::{self, col, values};

use crate::AppState;
use crate::actions::stripe::post;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::LegalEntityPolicy;

#[derive(Serialize, utoipa::ToSchema)]
pub struct StripeLink {
    /// Pagina di Stripe dove l'entità completa o aggiorna il suo account.
    pub url: String,
}

/// Collega l'entità a Stripe: crea l'account (Standard) la prima volta e restituisce il link
/// all'onboarding di Stripe. Permesso `structure.manage`.
#[utoipa::path(post, path = "/legal-entities/{legal_entity}/stripe-onboarding", tag = "money",
    params(("legal_entity" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = StripeLink), (status = 400, body = ErrorBody, description = "`payment.invalid`: Stripe non configurato"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(entity): Params<Uuid>,
) -> laravel::Result<Json<StripeLink>> {
    let stripe = state
        .stripe
        .as_deref()
        .ok_or_else(|| AppError::PaymentInvalid("Stripe non configurato".into()))?;
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    if !db::table("legal_entity")
        .filter(col("id").eq(entity))
        .exists()
        .await?
    {
        return Err(AppError::NotFound.into());
    }
    let known: Option<String> = db::table("platform.stripe_account")
        .filter(col("tenant_id").eq(current.tenant.id) & col("legal_entity_id").eq(entity))
        .value("account_id")
        .await?;
    let account = match known {
        Some(account) => account,
        None => {
            let created = post(stripe, "/accounts", None, &[("type", "standard".into())]).await?;
            let account = created["id"].as_str().unwrap_or_default().to_owned();
            db::table("platform.stripe_account")
                .insert(values! {
                    account_id: account.as_str(),
                    tenant_id: current.tenant.id,
                    legal_entity_id: entity,
                })
                .await?;
            account
        }
    };
    // l'account resta registrato anche se il link non riesce: si riprova con lo stesso
    let back = format!(
        "{}/impostazioni/organizzazione",
        crate::recovery::origin(&headers, state.secure_cookies)
    );
    let link = post(
        stripe,
        "/account_links",
        None,
        &[
            ("account", account),
            ("refresh_url", back.clone()),
            ("return_url", back),
            ("type", "account_onboarding".into()),
        ],
    )
    .await?;
    Ok(Json(StripeLink {
        url: link["url"].as_str().unwrap_or_default().into(),
    }))
}

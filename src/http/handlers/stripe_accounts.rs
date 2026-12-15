//! Collegamento di un'entità al suo conto Stripe, con la sua chiave.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Inject};

use crate::AppState;
use crate::actions::{provider_accounts, stripe};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{LegalEntity, LegalEntityPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct StripeAccountInput {
    /// La chiave con restrizioni (`rk_…`) o segreta (`sk_…`); `_test_` è l'ambiente di prova.
    pub secret: String,
}

/// Collega Stripe o cambia la chiave, dopo averla provata su Stripe. Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/stripe", tag = "money",
    params(("legal_entity" = Uuid, Path)), request_body = StripeAccountInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`): chiave non accettata da Stripe"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    state: Inject<AppState>,
    current: CurrentAccount,
    entity: LegalEntity,
    Valid(a): Valid<StripeAccountInput>,
) -> laravel::Result<NoContent> {
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let keys = stripe::keys_from(a.secret.trim())?;
    stripe::try_keys(&state, &keys).await?;
    provider_accounts::save(&state, current.tenant.id, entity.id, "stripe", &keys).await?;
    Ok(NoContent)
}

/// Scollega Stripe: la chiave si cancella e la carta non compare più. Non si scollega con un
/// pagamento in corso. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/legal-entities/{legal_entity}/stripe", tag = "money",
    params(("legal_entity" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`payment.invalid`: pagamenti in corso"),
              (status = 404, body = ErrorBody)))]
pub async fn destroy(current: CurrentAccount, entity: LegalEntity) -> laravel::Result<NoContent> {
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    provider_accounts::disconnect(entity.id, "stripe").await?;
    Ok(NoContent)
}

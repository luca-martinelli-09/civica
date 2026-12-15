//! Collegamento di un'entità al suo conto PayPal Business, con le chiavi dell'app PayPal.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Inject};

use crate::AppState;
use crate::actions::paypal::{Keys, keys_of, save};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{LegalEntity, LegalEntityPolicy, PaymentProviderAccount};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PaypalAccountInput {
    /// `sandbox` (prove) o `live`.
    pub environment: String,
    pub client_id: String,
    /// Assente = resta quello salvato.
    #[serde(default)]
    pub secret: Option<String>,
}

/// Collega PayPal o cambia le chiavi, dopo averle provate su PayPal. Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/paypal", tag = "money",
    params(("legal_entity" = Uuid, Path)), request_body = PaypalAccountInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`): chiavi non accettate da PayPal"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    state: Inject<AppState>,
    current: CurrentAccount,
    entity: LegalEntity,
    Valid(a): Valid<PaypalAccountInput>,
) -> laravel::Result<NoContent> {
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let invalid = |d: &str| AppError::PaymentInvalid(d.into());
    if !["sandbox", "live"].contains(&a.environment.as_str()) {
        return Err(invalid("ambiente PayPal").into());
    }
    let client_id = a.client_id.trim().to_owned();
    let secret = match a
        .secret
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
    {
        Some(secret) => Some(secret),
        None => keys_of(&state, entity.id).await?.map(|k| k.secret),
    };
    let (false, Some(secret)) = (client_id.is_empty(), secret) else {
        return Err(invalid("servono client ID e secret di PayPal").into());
    };
    let keys = Keys {
        environment: a.environment,
        client_id,
        secret,
    };
    save(&state, current.tenant.id, entity.id, &keys).await?;
    Ok(NoContent)
}

/// Scollega PayPal: le chiavi si cancellano e il metodo non compare più. Non si scollega con un
/// pagamento in corso, di cui non si saprebbe l'esito. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/legal-entities/{legal_entity}/paypal", tag = "money",
    params(("legal_entity" = Uuid, Path)), security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`payment.invalid`: pagamenti in corso"),
              (status = 404, body = ErrorBody)))]
pub async fn destroy(current: CurrentAccount, entity: LegalEntity) -> laravel::Result<NoContent> {
    use crate::models::Payment;
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let waiting = Payment::query()
        .filter(Payment::legal_entity_id.eq(entity.id) & Payment::provider.eq("paypal"))
        .filter(Payment::status.eq("pending"))
        .exists()
        .await?;
    if waiting {
        return Err(AppError::PaymentInvalid(
            "c'è un pagamento PayPal in corso: riprova quando è concluso (al più un giorno)".into(),
        )
        .into());
    }
    PaymentProviderAccount::query()
        .filter(PaymentProviderAccount::legal_entity_id.eq(entity.id))
        .filter(PaymentProviderAccount::provider.eq("paypal"))
        .delete()
        .await?;
    Ok(NoContent)
}

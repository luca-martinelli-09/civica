//! Metodi di pagamento delle entità: quali sono accesi, quali sono pronti e come sono collegati i
//! provider.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::model::update as save;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::payment_methods::{MethodState, states};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{LegalEntity, LegalEntityPolicy, PaymentProviderAccount};

/// Il conto PayPal collegato; il secret non si rilegge.
#[derive(Serialize, utoipa::ToSchema)]
pub struct PaypalAccount {
    /// `sandbox` (prove) o `live`.
    pub environment: String,
    pub client_id: String,
}

/// Il conto Stripe collegato; la chiave non si rilegge.
#[derive(Serialize, utoipa::ToSchema)]
pub struct StripeAccount {
    /// `sandbox` (prove) o `live`.
    pub environment: String,
    /// La chiave abbreviata, per riconoscerla.
    pub key: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct EntityPaymentMethods {
    pub legal_entity_id: Uuid,
    pub name: String,
    pub methods: Vec<MethodState>,
    pub iban: Option<String>,
    /// Le istruzioni scritte dall'ente, mostrate insieme ai metodi.
    pub instructions: Option<String>,
    pub stripe: Option<StripeAccount>,
    pub paypal: Option<PaypalAccount>,
}

/// I metodi di pagamento di ogni entità. Permesso `structure.manage`.
#[utoipa::path(get, path = "/payment-methods", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<EntityPaymentMethods>), (status = 403, body = ErrorBody)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<EntityPaymentMethods>>> {
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let entities = LegalEntity::query()
        .order_by(LegalEntity::name)
        .get()
        .await?;
    let accounts = PaymentProviderAccount::query().get().await?;
    let mut out = Vec::with_capacity(entities.len());
    for e in entities {
        let account = |provider: &str| {
            accounts
                .iter()
                .find(|a| a.legal_entity_id == e.id && a.provider == provider)
        };
        out.push(EntityPaymentMethods {
            methods: states(e.id).await?,
            stripe: account("stripe").map(|a| StripeAccount {
                environment: a.environment.clone(),
                key: a.client_id.clone(),
            }),
            paypal: account("paypal").map(|a| PaypalAccount {
                environment: a.environment.clone(),
                client_id: a.client_id.clone(),
            }),
            legal_entity_id: e.id,
            name: e.name,
            iban: e.sepa_iban,
            instructions: e.payment_instructions,
        });
    }
    Ok(Json(out))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PaymentMethodsInput {
    /// I metodi accesi: `card`, `paypal`, `card_test`, `bank_transfer`, `cash`; vuoto = nessuno.
    pub enabled: Vec<String>,
    /// L'IBAN dell'entità: chi paga con bonifico lo vede, e da qui partono i bonifici ai
    /// collaboratori. Serve se il bonifico è acceso.
    pub iban: Option<String>,
    pub instructions: Option<String>,
}

/// Accende e spegne i metodi dell'entità, con IBAN e istruzioni. Permesso `structure.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/payment-methods", tag = "money",
    params(("legal_entity" = Uuid, Path)), request_body = PaymentMethodsInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    mut entity: LegalEntity,
    Valid(m): Valid<PaymentMethodsInput>,
) -> laravel::Result<NoContent> {
    current.authorize(LegalEntityPolicy::manage, ()).await?;
    let invalid = |d: &str| AppError::PaymentInvalid(d.into());
    let text = |t: Option<String>| t.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty());
    let iban = match text(m.iban) {
        Some(t) => Some(crate::bank_files::iban(&t).ok_or_else(|| invalid("IBAN dell'entità"))?),
        None => None,
    };
    let enabled =
        crate::actions::payment_methods::clean(&m.enabled).map_err(AppError::PaymentInvalid)?;
    if iban.is_none() && enabled.iter().any(|x| x == "bank_transfer") {
        return Err(invalid("per il bonifico serve l'IBAN").into());
    }
    let instructions = text(m.instructions);
    if instructions
        .as_deref()
        .is_some_and(|t| t.chars().count() > 2000)
    {
        return Err(invalid("come pagare: al massimo 2000 caratteri").into());
    }
    save!(entity {
        payment_methods: serde_json::json!(enabled),
        sepa_iban: iban,
        payment_instructions: instructions,
    })
    .await?;
    Ok(NoContent)
}

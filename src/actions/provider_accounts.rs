//! Le chiavi dei provider di pagamento di ogni entità (`payment_provider_account`), col segreto
//! cifrato con la chiave dell'ente.

use uuid::Uuid;

use crate::AppState;
use crate::error::AppError;
use crate::models::{Payment, PaymentProviderAccount};
use crate::sql::Fetch as _;

const CONTEXT: &str = "payment_provider.secret";

/// Le chiavi di un'entità, in chiaro solo in memoria.
pub struct Keys {
    /// `sandbox` o `live`.
    pub environment: String,
    /// PayPal: il client ID. Stripe: la chiave abbreviata, per riconoscerla.
    pub client_id: String,
    pub secret: String,
}

/// Le chiavi dell'entità presso il provider, se l'ha collegato.
pub async fn keys_of(
    state: &AppState,
    entity: Uuid,
    provider: &str,
) -> Result<Option<Keys>, AppError> {
    let Some(a) = PaymentProviderAccount::query()
        .filter(PaymentProviderAccount::legal_entity_id.eq(entity))
        .filter(PaymentProviderAccount::provider.eq(provider))
        .first()
        .await?
    else {
        return Ok(None);
    };
    let secret =
        crate::crypto::decrypt(&state.master_key, a.tenant_id, CONTEXT, &a.secret_enc).await?;
    Ok(Some(Keys {
        environment: a.environment,
        client_id: a.client_id,
        secret: String::from_utf8(secret).map_err(|e| AppError::Internal(e.to_string()))?,
    }))
}

/// Salva le chiavi, già provate presso il provider.
pub async fn save(
    state: &AppState,
    tenant: Uuid,
    entity: Uuid,
    provider: &str,
    keys: &Keys,
) -> Result<(), AppError> {
    let secret =
        crate::crypto::encrypt(&state.master_key, tenant, CONTEXT, keys.secret.as_bytes()).await?;
    // SQL: upsert sul vincolo di un conto per entità e provider
    crate::sql::query(
        "insert into payment_provider_account (legal_entity_id, provider, environment, client_id, secret_enc)
         values ($1, $2, $3, $4, $5)
         on conflict (tenant_id, legal_entity_id, provider) do update
            set environment = excluded.environment, client_id = excluded.client_id, secret_enc = excluded.secret_enc",
    )
    .bind(entity)
    .bind(provider)
    .bind(&keys.environment)
    .bind(&keys.client_id)
    .bind(secret)
    .exec()
    .await?;
    Ok(())
}

/// Cancella le chiavi. Non con un pagamento in corso, di cui non si saprebbe l'esito.
pub async fn disconnect(entity: Uuid, provider: &str) -> Result<(), AppError> {
    let waiting = Payment::query()
        .filter(Payment::legal_entity_id.eq(entity) & Payment::provider.eq(provider))
        .filter(Payment::status.eq("pending"))
        .exists()
        .await?;
    if waiting {
        return Err(AppError::PaymentInvalid(
            "c'è un pagamento in corso: riprova quando è concluso (al più un giorno)".into(),
        ));
    }
    PaymentProviderAccount::query()
        .filter(PaymentProviderAccount::legal_entity_id.eq(entity))
        .filter(PaymentProviderAccount::provider.eq(provider))
        .delete()
        .await?;
    Ok(())
}

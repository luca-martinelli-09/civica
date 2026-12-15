use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Il conto di un'entità presso un provider di pagamento, con le sue chiavi.
#[model(table = "payment_provider_account")]
pub struct PaymentProviderAccount {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    /// `stripe` o `paypal`.
    pub provider: String,
    /// `sandbox` o `live`.
    pub environment: String,
    /// PayPal: il client ID. Stripe: la chiave abbreviata, per riconoscerla.
    pub client_id: String,
    /// Cifrato con la chiave dell'ente.
    pub secret_enc: Vec<u8>,
    #[default]
    pub created_at: Timestamp,
}

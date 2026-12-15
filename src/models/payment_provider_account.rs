use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;

/// Il conto di un'entità presso un provider di pagamento, con le sue chiavi (PayPal). Stripe non è
/// qui: il suo account si collega dalla piattaforma (`platform.stripe_account`).
#[model(table = "payment_provider_account")]
pub struct PaymentProviderAccount {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    /// `paypal`.
    pub provider: String,
    /// `sandbox` o `live`.
    pub environment: String,
    pub client_id: String,
    /// Cifrato con la chiave dell'ente.
    pub secret_enc: Vec<u8>,
    #[default]
    pub created_at: Timestamp,
}

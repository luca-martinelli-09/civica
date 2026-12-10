use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::Value;

/// Documento fiscale numerato: ricevuta, ricevuta per erogazione liberale, fattura, nota di
/// credito. Il numero viene da `next_document_number`; i dati sono copie al momento dell'emissione.
#[model(table = "fiscal_document")]
pub struct FiscalDocument {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    /// `receipt`, `donation_receipt`, `invoice`, `credit_note`.
    pub kind: String,
    #[default]
    pub series: String,
    pub year: i16,
    pub number: i32,
    pub issued_on: Date,
    pub payment_id: Option<Uuid>,
    pub related_document_id: Option<Uuid>,
    pub issuer: Value,
    pub recipient: Value,
    /// Il soggetto destinatario, se è in anagrafica.
    pub recipient_party_id: Option<Uuid>,
    pub beneficiary: Option<Value>,
    pub lines: Value,
    pub total_cents: i64,
    pub pdf_key: Option<String>,
    #[default]
    pub created_at: Timestamp,
    pub document_template_id: Option<Uuid>,
    pub data: Option<Value>,
    pub verification_code: Option<String>,
}

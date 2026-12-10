use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::Value;

/// Addebito a una persona o a un ente socio: da un'iscrizione, una prenotazione, un prestito, una quota o a mano.
#[model(table = "charge")]
pub struct Charge {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub section_id: Option<Uuid>,
    /// A chi si riferisce: una persona o un ente socio (`organization_id`), mai entrambi.
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    pub enrollment_id: Option<Uuid>,
    pub kind: Option<String>,
    pub description: String,
    pub season_id: Option<Uuid>,
    pub fiscal_year: Option<i16>,
    pub list_amount_cents: i64,
    #[default]
    pub created_at: Timestamp,
    pub created_by_account_id: Option<Uuid>,
    pub cancelled_at: Option<Timestamp>,
    pub cancel_reason: Option<String>,
    pub revenue_category_id: Option<Uuid>,
    pub revenue_nature_code: Option<String>,
    pub offer_price_id: Option<Uuid>,
    /// `enrollment`, `booking`, `loan`, `practice`, `manual`, `late_fee`, `import`, `ticket`.
    #[default]
    pub source: String,
    #[default]
    pub applied_rules: Value,
    pub offer_option_choice_id: Option<Uuid>,
    pub section_split: Option<Value>,
}

/// Sconto, maggiorazione, abbuono: righe esplicite sull'addebito, mai modifiche.
#[model(table = "charge_adjustment")]
pub struct ChargeAdjustment {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub charge_id: Uuid,
    pub kind: String,
    /// Negativo = riduzione.
    pub amount_cents: i64,
    pub reason: String,
    #[default]
    pub created_at: Timestamp,
    pub created_by_account_id: Option<Uuid>,
}

/// Rata di un addebito.
#[model(table = "installment")]
pub struct Installment {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub charge_id: Uuid,
    pub seq: i16,
    pub due_date: laravel::time::civil::Date,
    pub amount_cents: i64,
    pub cancelled_at: Option<Timestamp>,
    pub cancel_reason: Option<String>,
    pub late_fee_for_installment_id: Option<Uuid>,
}

/// Piano rate: le sue righe (`installment_plan_line`, chiave composta) passano dal query builder.
#[model(table = "installment_plan")]
pub struct InstallmentPlan {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub name_i18n: Value,
    pub code: String,
}

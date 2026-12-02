use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::Value;

/// Consegna di un bene singolo o di pezzi di un articolo a una persona o a un'organizzazione.
#[model(table = "asset_loan")]
pub struct AssetLoan {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub asset_id: Option<Uuid>,
    pub asset_stock_id: Option<Uuid>,
    #[default]
    pub quantity: i32,
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    /// Codice dell'elenco `loan_kinds`.
    pub kind: String,
    pub enrollment_id: Option<Uuid>,
    #[default]
    pub starts_on: Date,
    pub due_on: Option<Date>,
    pub returned_on: Option<Date>,
    pub condition_out: Option<String>,
    pub condition_in: Option<String>,
    /// Accessori consegnati (array di testi).
    #[default]
    pub accessories: Value,
    pub deposit_charge_id: Option<Uuid>,
    pub note: Option<String>,
    #[default]
    pub created_at: Timestamp,
    pub by_account_id: Option<Uuid>,
    pub signed_received_on: Option<Date>,
    /// Accessori non ancora rientrati dopo la restituzione (array di testi).
    #[default]
    pub accessories_missing: Value,
}

impl AssetLoan {
    /// Gli accessori consegnati.
    pub fn accessory_list(&self) -> Vec<String> {
        serde_json::from_value(self.accessories.clone()).unwrap_or_default()
    }

    /// Gli accessori ancora mancanti.
    pub fn missing_list(&self) -> Vec<String> {
        serde_json::from_value(self.accessories_missing.clone()).unwrap_or_default()
    }

    /// La nota con una riga in più in fondo.
    pub fn note_with(&self, line: &str) -> String {
        match &self.note {
            Some(note) => format!("{note}\n{line}"),
            None => line.to_owned(),
        }
    }
}

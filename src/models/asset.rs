use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde_json::Value;

use crate::auth::CurrentAccount;
use crate::permissions::{INVENTORY_MANAGE, LOAN_MANAGE, PERSON_READ};

/// Categoria di bene: beni singoli (`item`) o articoli a quantità per variante (`stock`).
#[model(table = "asset_category")]
pub struct AssetCategory {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub code: String,
    pub name_i18n: Value,
    /// `item` o `stock`.
    #[default]
    pub mode: String,
    pub variant_option_list_id: Option<Uuid>,
    #[default]
    pub active: bool,
}

/// Bene singolo, col codice d'inventario stampato nel QR.
#[model(table = "asset")]
pub struct Asset {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub asset_category_id: Uuid,
    pub section_id: Uuid,
    pub code: String,
    pub name: String,
    pub serial_number: Option<String>,
    pub location: Option<String>,
    #[default]
    pub status: String,
    #[default]
    pub condition: String,
    #[default]
    pub custom: Value,
    pub acquisition: Option<Value>,
    pub value_cents: Option<i64>,
    pub disposed_on: Option<Date>,
    pub disposal_reason: Option<String>,
    #[default]
    pub created_at: Timestamp,
    #[default]
    pub accessories: Value,
}

/// Articolo a quantità: categoria, sezione, variante e ubicazione.
#[model(table = "asset_stock")]
pub struct AssetStock {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub asset_category_id: Uuid,
    pub section_id: Uuid,
    #[default]
    pub variant: String,
    #[default]
    pub location: String,
    pub quantity_total: i32,
}

/// Manutenzione o revisione di un bene.
#[model(table = "asset_maintenance")]
pub struct AssetMaintenance {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub asset_id: Uuid,
    pub done_on: Date,
    pub provider: Option<String>,
    pub cost_cents: Option<i64>,
    pub outcome: Option<String>,
    pub next_due: Option<Date>,
    pub reminded_on: Option<Date>,
}

pub struct InventoryPolicy;

#[policy]
impl InventoryPolicy {
    /// Beni, consegne, giri e file: chi vede tutte le persone o lavora coi beni. Non si dividono
    /// per sezione, quindi un ruolo limitato non basta.
    pub async fn view_any(account: &CurrentAccount) -> laravel::Result<Access> {
        if crate::permissions::everywhere(account.id, PERSON_READ).await? {
            return Ok(Access::allow());
        }
        if account
            .permits_any(&[INVENTORY_MANAGE, LOAN_MANAGE])
            .await?
            .allowed()
        {
            return Ok(Access::allow());
        }
        Ok(Access::deny("auth.forbidden"))
    }

    /// Categorie, beni, articoli, manutenzioni, giri e file.
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(INVENTORY_MANAGE).await
    }

    /// Consegne, restituzioni e richieste dal portale.
    pub async fn lend(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(LOAN_MANAGE).await
    }
}

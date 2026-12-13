use laravel::auth::{Access, policy};
use laravel::model::model;
use laravel::str::Uuid;

use crate::auth::CurrentAccount;
use crate::permissions::STRUCTURE_MANAGE;

/// I termini del vocabolario che un ente può rinominare.
pub const TERMS: &[&str] = &[
    "section",
    "offer",
    "participant",
    "staff",
    "occurrence",
    "event",
    "space",
];

/// Etichette di un termine del vocabolario per tutto l'ente o per un'unità: per lingua,
/// `[singolare, plurale]`, es. `{"it": ["allievo", "allievi"]}`.
#[model(table = "term_label")]
pub struct TermLabel {
    #[default]
    pub tenant_id: Uuid,
    pub id: Uuid,
    pub section_id: Option<Uuid>,
    pub term: String,
    pub labels: serde_json::Value,
}

pub struct TermLabelPolicy;

#[policy]
impl TermLabelPolicy {
    pub async fn manage(account: &CurrentAccount) -> laravel::Result<Access> {
        account.permits(STRUCTURE_MANAGE).await
    }
}

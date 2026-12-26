//! La classificazione dei movimenti della prima nota: tag, centro di costo e conto, su più insieme.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::ledger::invalid;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::movements::MovementRef;
use crate::models::LedgerPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ClassifyInput {
    pub movements: Vec<MovementRef>,
    /// Tag da aggiungere.
    #[serde(default)]
    pub add_tag_ids: Vec<Uuid>,
    /// Tag da togliere.
    #[serde(default)]
    pub remove_tag_ids: Vec<Uuid>,
    /// Centro di costo da assegnare; `clear_cost_center` per toglierlo.
    pub cost_center_id: Option<Uuid>,
    #[serde(default)]
    pub clear_cost_center: bool,
    /// Conto su cui è arrivato l'incasso (solo incassi); la riga della banca abbinata si scollega.
    #[serde(default)]
    pub cash_account_id: Option<Uuid>,
}

const SOURCES: &[&str] = &[
    "payment",
    "payment_fee",
    "refund",
    "compensation",
    "expense_claim",
    "expense",
    "cash_entry",
    "cash_transfer",
];

/// Porta un incasso su un conto attivo della sua stessa entità, scollegando la riga della banca.
async fn assign_account(m: &MovementRef, account: Uuid) -> Result<(), AppError> {
    if m.source != "payment" {
        return Err(invalid("il conto si assegna solo agli incassi"));
    }
    let edit = crate::actions::movement_edits::MovementEdit {
        day: None,
        amount_cents: None,
        cash_account_id: Some(account),
        method: None,
        party_id: None,
        description: None,
        classification: None,
    };
    crate::actions::movement_edits::edit("payment", m.source_id, &edit).await?;
    Ok(())
}

/// Tag, centro di costo e conto (degli incassi) su più movimenti insieme. Permesso `ledger.manage`.
#[utoipa::path(post, path = "/movements/classification", tag = "ledger", request_body = ClassifyInput,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(c): Valid<ClassifyInput>,
) -> laravel::Result<NoContent> {
    if c.movements
        .iter()
        .any(|m| !SOURCES.contains(&m.source.as_str()))
    {
        return Err(invalid("origine del movimento").into());
    }
    let sources: Vec<&str> = c.movements.iter().map(|m| m.source.as_str()).collect();
    let ids: Vec<Uuid> = c.movements.iter().map(|m| m.source_id).collect();
    current.authorize(LedgerPolicy::manage, ()).await?;
    if let Some(account) = c.cash_account_id {
        current
            .authorize(crate::models::PaymentPolicy::whole, ())
            .await?;
        for m in &c.movements {
            assign_account(m, account).await?;
        }
    }
    crate::actions::data::movements::add_tags(&c.add_tag_ids, &sources, &ids).await?;
    crate::actions::data::movements::remove_tags(&c.remove_tag_ids, &sources, &ids).await?;
    if c.clear_cost_center || c.cost_center_id.is_some() {
        crate::actions::data::movements::clear_cost_center(&sources, &ids).await?;
    }
    if let Some(cc) = c.cost_center_id {
        crate::actions::data::movements::set_cost_center(&sources, &ids, cc).await?;
    }
    Ok(NoContent)
}

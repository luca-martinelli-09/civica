//! Il soggetto (persona o organizzazione) di spese, preventivi, fatture e pratiche: chi chiama
//! dà `party_id`, oppure la vecchia `organization_id`, e si salva nella coppia di colonne.

use uuid::Uuid;

use crate::error::AppError;
use crate::models;

/// La coppia di colonne di un soggetto: al più una delle due.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pair {
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
}

/// Da `party_id` (o dalla vecchia `organization_id`) alla coppia di colonne. Un soggetto che non
/// c'è o fuori dalla portata dell'operatore è un 404; `organization_id` diversa da `party_id` è
/// `party.kind_mismatch`.
pub async fn pair(party_id: Option<Uuid>, organization_id: Option<Uuid>) -> Result<Pair, AppError> {
    let Some(id) = party_id else {
        return Ok(Pair {
            person_id: None,
            organization_id,
        });
    };
    if organization_id.is_some_and(|o| o != id) {
        return Err(AppError::PartyKindMismatch);
    }
    let party = models::Party::query()
        .filter(models::Party::id.eq(id))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    match party.kind.as_str() {
        "person" if organization_id.is_none() => Ok(Pair {
            person_id: Some(id),
            organization_id: None,
        }),
        "organization" => Ok(Pair {
            person_id: None,
            organization_id: Some(id),
        }),
        _ => Err(AppError::PartyKindMismatch),
    }
}

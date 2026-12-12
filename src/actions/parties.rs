//! Il soggetto (persona o organizzazione) di spese, preventivi, fatture e pratiche: chi chiama
//! dà `party_id`, che si salva nella coppia di colonne.

use uuid::Uuid;

use crate::error::AppError;
use crate::models;

/// La coppia di colonne di un soggetto: al più una delle due.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pair {
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
}

/// Da `party_id` alla coppia di colonne. Un soggetto che non c'è, fuori dalla portata
/// dell'operatore o un'organizzazione nel cestino è un 404.
pub async fn pair(party_id: Option<Uuid>) -> Result<Pair, AppError> {
    let Some(id) = party_id else {
        return Ok(Pair {
            person_id: None,
            organization_id: None,
        });
    };
    let party = models::Party::query()
        .filter(models::Party::id.eq(id))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    match party.kind.as_str() {
        "person" => Ok(Pair {
            person_id: Some(id),
            organization_id: None,
        }),
        // un'organizzazione nel cestino si legge soltanto: niente documenti nuovi
        "organization" if party.deleted_at.is_some() => Err(AppError::NotFound),
        "organization" => Ok(Pair {
            person_id: None,
            organization_id: Some(id),
        }),
        _ => Err(AppError::PartyKindMismatch),
    }
}

//! Le operazioni in blocco sulle tessere di affiliazione: numeri in sequenza (un blocco di numeri
//! dato dall'ente), tipo, assicurazione, eliminazione.

use crate::http::Valid;
use laravel::http::Json;
use laravel::model::update;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::batch::{self, BatchOutcome};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, CardPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CardBatch {
    /// Nell'ordine in cui ricevono i numeri.
    pub card_ids: Vec<Uuid>,
    /// `number` (numeri in sequenza da `value`, es. `A000120`; le tessere già numerate si saltano
    /// con `card.numbered`), `card_type`, `insurance` (`value`, vuoto toglie) o `delete`.
    pub action: String,
    pub value: Option<String>,
}

/// Numeri in sequenza, tipo, assicurazione o eliminazione per più tessere. Permesso
/// `person.write`.
#[utoipa::path(post, path = "/cards/batch", tag = "persons", request_body = CardBatch,
    security(("session" = [])),
    responses((status = 200, body = BatchOutcome),
              (status = 400, body = ErrorBody, description = "`enrollment.bulk_invalid` (azione sconosciuta o numero iniziale senza cifre finali), `bulk.target_empty`, `bulk.too_many`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(b): Valid<CardBatch>,
) -> laravel::Result<Json<BatchOutcome>> {
    current.authorize(CardPolicy::write, ()).await?;
    let value = b.value.as_deref().map(str::trim).filter(|s| !s.is_empty());
    let out = match b.action.as_str() {
        "number" => {
            // un numero si consuma solo se la tessera lo riceve
            let next = std::sync::Mutex::new(
                value
                    .and_then(Sequence::parse)
                    .ok_or(AppError::BulkInvalid)?,
            );
            batch::each(&b.card_ids, |id| {
                let next = &next;
                async move {
                    let mut card = find(id).await?;
                    if card.card_number.is_some() {
                        return Err(AppError::InUse("card.numbered"));
                    }
                    let number = next.lock().map_err(|_| AppError::BulkInvalid)?.take();
                    update!(card {
                        card_number: number
                    })
                    .await?;
                    Ok(())
                }
            })
            .await?
        }
        "card_type" => {
            batch::each(&b.card_ids, |id| async move {
                let mut card = find(id).await?;
                update!(card { card_type: value }).await?;
                Ok(())
            })
            .await?
        }
        "insurance" => {
            batch::each(&b.card_ids, |id| async move {
                let mut card = find(id).await?;
                update!(card { insurance: value }).await?;
                Ok(())
            })
            .await?
        }
        "delete" => {
            batch::each(&b.card_ids, |id| async move {
                let gone = models::Card::query()
                    .filter(models::Card::id.eq(id))
                    .delete()
                    .await?;
                if gone == 0 {
                    return Err(AppError::NotFound);
                }
                Ok(())
            })
            .await?
        }
        _ => return Err(AppError::BulkInvalid.into()),
    };
    Ok(Json(out))
}

async fn find(id: Uuid) -> Result<models::Card, AppError> {
    models::Card::query()
        .filter(models::Card::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)
}

/// Numeri in sequenza da quello iniziale: il prefisso resta, le cifre finali crescono tenendo
/// gli zeri davanti (`A0099`, `A0100`…).
struct Sequence {
    prefix: String,
    number: u64,
    width: usize,
}

impl Sequence {
    fn parse(start: &str) -> Option<Self> {
        let digits = start.len() - start.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let (prefix, tail) = start.split_at(start.len() - digits);
        Some(Self {
            prefix: prefix.to_owned(),
            number: tail.parse().ok()?,
            width: digits,
        })
    }

    /// Il numero di adesso; il prossimo cresce di uno.
    fn take(&mut self) -> String {
        let out = format!("{}{:0width$}", self.prefix, self.number, width = self.width);
        self.number += 1;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::Sequence;

    #[test]
    fn numeri_in_sequenza() {
        let mut s = Sequence::parse("A0099").unwrap();
        assert_eq!([s.take(), s.take()], ["A0099", "A0100"]);
        let mut s = Sequence::parse("9").unwrap();
        assert_eq!([s.take(), s.take()], ["9", "10"]);
        assert!(Sequence::parse("ABC").is_none());
    }
}

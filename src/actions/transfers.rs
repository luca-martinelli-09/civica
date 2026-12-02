//! Listino e rate per i passaggi di un'iscrizione (usati da trasferimenti, sospensioni e iscrizioni).

use laravel::db::{self, col, values};
use uuid::Uuid;

/// Listino obbligatorio di un'offerta per una categoria di partecipante.
pub(crate) async fn list_total(offer: Uuid, category: Option<&str>) -> laravel::Result<i64> {
    Ok(db::table("offer_price")
        .filter(col("offer_id").eq(offer) & col("mandatory").eq(true))
        .filter(col("participant_category").is_null() | col("participant_category").eq(category))
        .sum("amount_cents")
        .await?
        .unwrap_or(0))
}

/// Annulla una rata col suo motivo.
pub(crate) async fn cancel_installment(id: Uuid, reason: &str) -> laravel::Result<u64> {
    db::table("installment")
        .filter(col("id").eq(id))
        .update(values! { cancelled_at: laravel::now().timestamp(), cancel_reason: reason })
        .await
}

/// Il numero della prossima rata di un addebito.
pub(crate) async fn next_seq(charge: Uuid) -> laravel::Result<i16> {
    let last: Option<i16> = db::table("installment")
        .filter(col("charge_id").eq(charge))
        .max("seq")
        .await?;
    Ok(last.unwrap_or(0) + 1)
}

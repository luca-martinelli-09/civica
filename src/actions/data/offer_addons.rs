//! Le query di `http::handlers::offer_addons`.

use laravel::db::{self, values};
use uuid::Uuid;

/// Aggiunge gli add-on all'offerta; quelli che ci sono già restano (`on conflict do nothing`).
pub async fn add(offer: Uuid, addon_offer_ids: &[Uuid]) -> laravel::Result<u64> {
    let rows: Vec<_> = addon_offer_ids
        .iter()
        .map(|addon| values! { offer_id: offer, addon_offer_id: *addon })
        .collect();
    db::table("offer_addon").insert_or_ignore(rows).await
}

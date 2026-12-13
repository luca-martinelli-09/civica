//! Le query di `http::handlers::offer_teachers`.

use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::actions::offers::Teacher;

/// Gli insegnanti del corso, per cognome e nome.
pub async fn list(offer: Uuid) -> laravel::Result<Vec<Teacher>> {
    db::table("offer_teacher as t")
        .join("person as p", col("p.id").eq(col("t.person_id")))
        .select(["p.id as person_id"])
        .add_select([db::raw!("concat_ws(' ', p.first_name, p.last_name)").alias("name")])
        .filter(col("t.offer_id").eq(offer))
        .order_by("p.last_name")
        .order_by("p.first_name")
        .get()
        .await
}

/// Toglie dal corso gli insegnanti che non sono fra `person_ids`.
pub async fn remove_others(offer: Uuid, person_ids: &[Uuid]) -> laravel::Result<()> {
    db::table("offer_teacher")
        .filter(col("offer_id").eq(offer) & col("person_id").is_not_in(person_ids))
        .delete()
        .await?;
    Ok(())
}

/// Aggiunge gli insegnanti al corso; quelli che ci sono già restano (`on conflict do nothing`).
pub async fn add(offer: Uuid, person_ids: &[Uuid]) -> laravel::Result<u64> {
    let rows: Vec<_> = person_ids
        .iter()
        .map(|person| values! { offer_id: offer, person_id: *person })
        .collect();
    db::table("offer_teacher").insert_or_ignore(rows).await
}

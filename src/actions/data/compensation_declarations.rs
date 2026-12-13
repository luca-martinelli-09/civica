//! Le query di `http::handlers::compensation_declarations`.

use laravel::db::{self, values};
use uuid::Uuid;

/// Salva (o aggiorna) la dichiarazione dell'anno con la data di oggi.
pub async fn declare(person: Uuid, in_year: i16, cents: i64) -> laravel::Result<()> {
    db::table("compensation_declaration")
        .upsert(
            values! {
                person_id: person,
                year: in_year,
                other_entities_cents: cents,
            },
            ["tenant_id", "person_id", "year"],
            values! {
                other_entities_cents: db::excluded("other_entities_cents"),
                declared_on: db::raw!("(now() at time zone 'Europe/Rome')::date"),
            },
        )
        .await?;
    Ok(())
}

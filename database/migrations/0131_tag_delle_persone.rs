//! I tag delle persone: testi liberi per raggruppare l'anagrafica (es. «coro», «volontari 2026»).
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("person", |table| {
            table.jsonb("tags").default("[]");
            table.check(
                "person_tags_check",
                db::raw!("jsonb_typeof(tags) = 'array'"),
            );
        })
        .await?;
    Ok(())
}

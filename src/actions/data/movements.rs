//! Le query di `http::handlers::movements`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Aggiunge i tag ai movimenti (`sources` e `ids` vanno a coppie).
pub async fn add_tags(tag_ids: &[Uuid], sources: &[&str], ids: &[Uuid]) -> laravel::Result<()> {
    // SQL: tag per movimento in una sola istruzione da tre array (`unnest`)
    crate::sql::query(
        "insert into tag_link (tag_id, source, source_id)
         select t, m.source, m.source_id from unnest($1::uuid[]) t, unnest($2::text[], $3::uuid[]) m(source, source_id)
         on conflict do nothing",
    )
    .bind(tag_ids)
    .bind(sources)
    .bind(ids)
    .exec()
    .await?;
    Ok(())
}

/// Toglie i tag dai movimenti.
pub async fn remove_tags(tag_ids: &[Uuid], sources: &[&str], ids: &[Uuid]) -> laravel::Result<()> {
    // SQL: tag per movimento in una sola istruzione da tre array (`unnest`)
    crate::sql::query(
        "delete from tag_link l using unnest($2::text[], $3::uuid[]) m(source, source_id)
         where l.tag_id = any($1) and l.source = m.source and l.source_id = m.source_id",
    )
    .bind(tag_ids)
    .bind(sources)
    .bind(ids)
    .exec()
    .await?;
    Ok(())
}

/// Toglie il centro di costo dai movimenti.
pub async fn clear_cost_center(sources: &[&str], ids: &[Uuid]) -> laravel::Result<()> {
    // SQL: centri di costo per movimento in una sola istruzione da due array (`unnest`)
    crate::sql::query(
        "delete from cost_center_link l using unnest($1::text[], $2::uuid[]) m(source, source_id)
         where l.source = m.source and l.source_id = m.source_id",
    )
    .bind(sources)
    .bind(ids)
    .exec()
    .await?;
    Ok(())
}

/// Assegna il centro di costo ai movimenti.
pub async fn set_cost_center(sources: &[&str], ids: &[Uuid], cc: Uuid) -> laravel::Result<()> {
    // SQL: centri di costo per movimento in una sola istruzione da due array (`unnest`)
    crate::sql::query(
        "insert into cost_center_link (source, source_id, cost_center_id)
         select m.source, m.source_id, $3 from unnest($1::text[], $2::uuid[]) m(source, source_id)",
    )
    .bind(sources)
    .bind(ids)
    .bind(cc)
    .exec()
    .await?;
    Ok(())
}

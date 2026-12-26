//! Le query di `http::handlers::merges`.

use chrono::{DateTime, Utc};
use serde_json::Value;
use uuid::Uuid;

use crate::actions::media::Collection;
use crate::error::AppError;
use crate::sql::Fetch as _;

/// Sposta sulla scheda che resta i collegamenti della scheda unita.
pub async fn move_refs(kept: Uuid, merged: Uuid) -> Result<(), AppError> {
    // SQL: funzione del database che sposta i collegamenti della scheda unita
    crate::sql::query("select merge_person_refs($1, $2)")
        .bind(kept)
        .bind(merged)
        .exec()
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) if db.message() == "merge.both_accounts" => AppError::MergeBothAccounts,
            Some(db) if db.is_unique_violation() || db.is_check_violation() => {
                AppError::MergeConflict
            }
            _ => e.into(),
        })?;
    Ok(())
}

/// Registra la fusione, annullabile per `undo_days` giorni: id, quando, fino a quando.
pub async fn record(
    kept: Uuid,
    merged: Uuid,
    resolution: Value,
    operation: Uuid,
    account: Uuid,
    undo_days: i32,
) -> laravel::Result<(Uuid, DateTime<Utc>, DateTime<Utc>)> {
    // SQL: `undo_until` a 30 giorni di calendario nel fuso dell'ente (`make_interval`), dallo stesso `now()`
    crate::sql::query(
        "insert into person_merge (kept_person_id, merged_person_id, resolution, operation_id,
                                   merged_by_account_id, undo_until)
         values ($1, $2, $3, $4, $5,
                 (((now() at time zone 'Europe/Rome') + make_interval(days => $6)) at time zone 'Europe/Rome') at time zone 'UTC')
         returning id, merged_at at time zone 'UTC', undo_until at time zone 'UTC'",
    )
    .bind(kept)
    .bind(merged)
    .bind(resolution)
    .bind(operation)
    .bind(account)
    .bind(undo_days)
    .one()
    .await
}

/// Segna la copia della foto come fatta dalla fusione.
pub async fn mark_photo_copy(copy: Uuid, merge: Uuid) -> laravel::Result<()> {
    // SQL: il segno della fusione nelle proprietà della copia
    crate::sql::query("update media set custom_properties = jsonb_build_object('merge_id', $2::text) where id = $1")
        .bind(copy)
        .bind(merge)
        .exec()
        .await?;
    Ok(())
}

/// Annulla le scritture dell'operazione.
pub async fn undo_operation(operation: Uuid) -> laravel::Result<()> {
    // SQL: funzione del database che annulla le scritture dell'operazione
    crate::sql::query("select undo_operation($1)")
        .bind(operation)
        .exec()
        .await?;
    Ok(())
}

/// Una tutela riaperta dall'annullamento, che dopo la fusione la segreteria ha chiuso sulla scheda
/// rimasta, si chiude anche qui: chi ha perso la tutela non la riprende.
pub async fn end_reopened_guardianships(merge: Uuid) -> laravel::Result<()> {
    // SQL: update con join sulla stessa tabella
    crate::sql::query(
        "update guardianship g set valid_to = greatest(k.valid_to, g.valid_from), end_reason = k.end_reason
         from guardianship k, person_merge m
         where m.id = $1 and g.valid_to is null and k.valid_to is not null
           and k.valid_to >= ((m.merged_at at time zone 'UTC') at time zone 'Europe/Rome')::date
           and ((g.guardian_id = m.merged_person_id and k.guardian_id = m.kept_person_id and k.ward_id = g.ward_id)
             or (g.ward_id = m.merged_person_id and k.ward_id = m.kept_person_id and k.guardian_id = g.guardian_id))
           and not exists (select 1 from guardianship o where o.valid_to is null
                             and o.guardian_id = k.guardian_id and o.ward_id = k.ward_id)",
    )
    .bind(merge)
    .exec()
    .await?;
    Ok(())
}

/// Le copie delle foto fatte dalla fusione.
pub async fn photo_copies(merge: Uuid) -> laravel::Result<Vec<Uuid>> {
    // SQL: le copie segnate con l'id della fusione
    crate::sql::query(
        "select id from media where model_type = $2 and collection = $3 and custom_properties->>'merge_id' = $1",
    )
    .bind(merge.to_string())
    .bind(Collection::PartyPhoto.model_type())
    .bind(Collection::PartyPhoto.name())
    .scalar_all()
    .await
}

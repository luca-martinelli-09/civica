//! Occupazione unica degli spazi (analisi §5.8): ogni uso dello spazio (lezione, prenotazione,
//! evento, chiusura) passa da `occupy`, che scrive l'occupazione sullo spazio e su tutti i
//! sottospazi: il vincolo di esclusione del database ferma i sovrapposti, così la palestra intera e
//! una metà non si prendono insieme mentre le due metà sì.

use crate::sql::Fetch as _;
use chrono::{DateTime, Utc};
use laravel::db::{self, col};
use uuid::Uuid;

use crate::error::AppError;
use crate::models;
use crate::support::time::from_utc;

/// Lo spazio e tutti i suoi sottospazi.
pub(crate) async fn within(space: Uuid) -> Result<Vec<Uuid>, AppError> {
    // SQL: CTE ricorsiva sui sottospazi
    Ok(crate::sql::query(
        "with recursive d(id) as (select $1::uuid union select s.id from space s join d on s.parent_space_id = d.id)
         select id from d",
    )
    .bind(space).scalar_all()
    .await?)
}

/// Occupa uno spazio (e i suoi sottospazi) per un periodo; `space.busy` se è già preso.
pub(crate) async fn occupy(
    space: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    source: &str,
    source_id: Uuid,
) -> Result<(), AppError> {
    if to <= from {
        return Err(AppError::SpaceInvalid("la fine viene dopo l'inizio".into()));
    }
    let spaces = within(space).await?;
    // SQL: una riga per sottospazio da un array (`unnest`), in una sola istruzione che il vincolo di
    // esclusione ferma
    crate::sql::query(
        "insert into space_occupation (space_id, starts_at, ends_at, source, source_id, origin_space_id)
         select unnest($1::uuid[]), $2::timestamptz at time zone 'UTC', $3::timestamptz at time zone 'UTC', $4, $5, $6",
    )
    .bind(&spaces)
    .bind(from)
    .bind(to)
    .bind(source)
    .bind(source_id)
    .bind(space)
    .exec()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        // esclusione violata: lo spazio, o un suo sottospazio, è già occupato
        Some(db) if db.code().as_deref() == Some("23P01") => AppError::SpaceBusy,
        _ => e.into(),
    })?;
    Ok(())
}

/// Occupa uno spazio condiviso per un orario: una riga sola per spazio e orario, che le altre
/// prenotazioni dello stesso orario riusano; `space.busy` se lo occupa altro (lezione, chiusura,
/// lo spazio che lo contiene).
pub(crate) async fn share(
    space: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<(), AppError> {
    let spaces = within(space).await?;
    // il vincolo di esclusione con `do nothing` salta le righe già presenti, nostre o di altri
    // SQL: `unnest` di un array, con `on conflict do nothing` sul vincolo di esclusione
    crate::sql::query(
        "insert into space_occupation (space_id, starts_at, ends_at, source, source_id, origin_space_id)
         select unnest($1::uuid[]), $2::timestamptz at time zone 'UTC', $3::timestamptz at time zone 'UTC', 'shared', $4, $4
         on conflict do nothing",
    )
    .bind(&spaces)
    .bind(from)
    .bind(to)
    .bind(space)
    .exec()
    .await?;
    let (from, to) = (from_utc(from), from_utc(to));
    let ours = db::table("space_occupation")
        .filter(col("space_id").is_in(&spaces))
        .filter(col("source").eq("shared") & col("source_id").eq(space))
        .filter(db::raw!(
            "starts_at = {from}::timestamptz at time zone 'UTC' and ends_at = {to}::timestamptz at time zone 'UTC'"
        ))
        .count()
        .await?;
    if ours < spaces.len() as u64 {
        return Err(AppError::SpaceBusy);
    }
    Ok(())
}

/// Libera i turni condivisi del periodo in cui non resta nessuna prenotazione attiva.
pub(crate) async fn unshare(
    space: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<(), AppError> {
    // lo stesso lucchetto di chi prenota (booking_flow::place): una prenotazione che nasce insieme
    // trova la riga condivisa già presente e non la rifà; senza lucchetto qui la si toglierebbe
    models::Space::query()
        .filter(models::Space::id.eq(space))
        .lock_for_update()
        .first()
        .await?;
    // SQL: sovrapposizione di intervalli (`tsrange`) con le prenotazioni attive
    crate::sql::query(
        "delete from space_occupation o
         where o.source = 'shared' and o.source_id = $1
           and tsrange(o.starts_at, o.ends_at) && tsrange($2::timestamptz at time zone 'UTC', $3::timestamptz at time zone 'UTC')
           and not exists (select 1 from booking b where b.space_id = $1 and b.status in ('held', 'pending', 'confirmed')
                                                      and tsrange(b.starts_at, b.ends_at) && tsrange(o.starts_at, o.ends_at))",
    )
    .bind(space)
    .bind(from)
    .bind(to).exec()
    .await?;
    Ok(())
}

/// Libera ciò che un'origine occupava (lezione spostata, prenotazione annullata, chiusura tolta).
pub(crate) async fn release(source: &str, source_id: Uuid) -> Result<(), AppError> {
    db::table("space_occupation")
        .filter(col("source").eq(source) & col("source_id").eq(source_id))
        .delete()
        .await?;
    Ok(())
}

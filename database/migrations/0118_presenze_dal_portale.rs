//! Presenze segnate dal portale col QR della lezione: quando e da chi, finché l'insegnante non
//! conferma (registrando la lezione la presenza torna una come le altre).
//! Si può rilanciare.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: `add column if not exists`
    tx.query(
        "alter table attendance add column if not exists checked_in_at timestamp",
    )
    .unprepared()
    .await?;
    Ok(())
}

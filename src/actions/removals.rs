//! L'eliminazione di ciò che si configura e si registra per sbaglio: si toglie solo ciò che niente
//! altro usa. Chi è collegato lo dicono i vincoli del database; dove un vincolo cancellerebbe a
//! cascata dei dati, o il legame è solo un codice in una condizione, si guarda prima.

use laravel::db::{self, col};
use uuid::Uuid;

use crate::error::AppError;
use crate::sql::Fetch as _;

/// Elimina la riga: `code` (409) se altri dati la usano, 404 se non c'è.
pub(crate) async fn remove(
    table: &'static str,
    id: Uuid,
    code: &'static str,
) -> Result<(), AppError> {
    let done = db::table(table)
        .filter(col("id").eq(id))
        .delete()
        .await
        .map_err(|e| match db::is_foreign_key_violation(&e) {
            true => AppError::InUse(code),
            false => e.into(),
        })?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// Rifiuta con `code` se una riga di `table` ha `column` = `id`: per i legami che il database
/// cancellerebbe a cascata.
pub(crate) async fn refuse_if_linked(
    table: &'static str,
    column: &'static str,
    id: Uuid,
    code: &'static str,
) -> Result<(), AppError> {
    let linked = db::table(table).filter(col(column).eq(id)).exists().await?;
    refuse_if(linked, code)
}

pub(crate) fn refuse_if(used: bool, code: &'static str) -> Result<(), AppError> {
    match used {
        true => Err(AppError::InUse(code)),
        false => Ok(()),
    }
}

/// Se una condizione (requisiti, controlli, prezzi, spazi, finestre d'iscrizione) usa il campo,
/// con quel valore quando c'è.
pub(crate) async fn named_in_conditions(
    field: &str,
    value: Option<&str>,
) -> Result<bool, AppError> {
    let quoted = |text: &str| serde_json::Value::from(text).to_string();
    // SQL: unione delle colonne jsonb con le condizioni, cercate come testo
    let named = crate::sql::query(
        "select exists (
            select 1 from (
                select condition::text as c from requirement_rule
                union all select condition::text from consistency_check
                union all select condition::text from price_rule
                union all select condition::text from price_list_item
                union all select condition::text from space_rate
                union all select booking_condition::text from space
                union all select enrollment_windows::text from offer) x
            where position($1 in c) > 0 and ($2::text is null or position($2 in c) > 0))",
    )
    .bind(quoted(field))
    .bind(value.map(quoted))
    .scalar_one()
    .await?;
    Ok(named)
}

/// Il codice della riga, per cercarlo nelle condizioni; 404 se non c'è.
pub(crate) async fn code_of(table: &'static str, id: Uuid) -> Result<String, AppError> {
    db::table(table)
        .filter(col("id").eq(id))
        .value("code")
        .await?
        .ok_or(AppError::NotFound)
}

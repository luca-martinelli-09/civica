//! Unione di due schede della stessa organizzazione (doppioni per codice fiscale o partita IVA).

use laravel::model::update;
use serde_json::json;
use uuid::Uuid;

use crate::actions::media::{self, Collection};
use crate::error::AppError;
use crate::events;
use crate::models::Organization;
use crate::sql::Fetch as _;
use crate::tenancy::start_operation;

/// Unisce `merged` in `kept`: ogni riferimento passa a `kept`, che prende i dati che gli mancano
/// (e i campi personalizzati che non ha); `merged` resta nel cestino col segno di dove è finita.
/// Le scritture condividono un `operation_id`, come la fusione delle persone.
pub async fn merge(kept: Uuid, merged: Uuid, account: Uuid) -> Result<(), AppError> {
    if kept == merged {
        return Err(AppError::MergeSame);
    }
    let found = Organization::query()
        .filter(Organization::id.is_in([kept, merged]) & Organization::is_current())
        .lock_for_update()
        .pluck(Organization::id)
        .await?;
    if found.len() != 2 {
        return Err(AppError::NotFound);
    }
    let operation = start_operation().await?;
    // SQL: funzione del database che sposta i riferimenti della scheda unita
    crate::sql::query("select merge_organization_refs($1, $2)")
        .bind(kept)
        .bind(merged)
        .exec()
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) if db.is_unique_violation() || db.is_check_violation() => {
                AppError::MergeConflict
            }
            _ => e.into(),
        })?;
    // SQL: i campi vuoti di chi resta presi dall'altra scheda, i campi personalizzati uniti
    // (vince chi resta), in un'istruzione sola fra due righe
    crate::sql::query(
        "update organization k
            set kind = coalesce(k.kind, m.kind), tax_code = coalesce(k.tax_code, m.tax_code),
                vat_number = coalesce(k.vat_number, m.vat_number), sdi_code = coalesce(k.sdi_code, m.sdi_code),
                pec = coalesce(k.pec, m.pec), email = coalesce(k.email, m.email),
                phone = coalesce(k.phone, m.phone), address = coalesce(k.address, m.address),
                custom = m.custom || k.custom
           from organization m
          where k.id = $1 and m.id = $2",
    )
    .bind(kept)
    .bind(merged)
    .exec()
    .await?;
    update!(Organization::query().filter(Organization::id.eq(merged)) {
        merged_into_organization_id: kept,
        deleted_at: laravel::now().timestamp(),
        deleted_by_account_id: account,
    })
    .await?;
    // la scheda tenuta senza foto prende una copia di quella dell'altra
    if media::first(Collection::PartyPhoto, kept).await?.is_none()
        && let Some(photo) = media::first(Collection::PartyPhoto, merged).await?
    {
        media::copy(&photo, kept).await?;
    }
    events::emit(
        "organization.merged",
        "organization",
        kept,
        json!({"merged_organization_id": merged, "operation_id": operation}),
    )
    .await?;
    Ok(())
}

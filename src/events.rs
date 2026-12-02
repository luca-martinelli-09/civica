//! Eventi di dominio ("succede qualcosa"): scritti nella stessa transazione della modifica,
//! così un evento esiste se e solo se la modifica è stata salvata. Li leggono webhook e automazioni.

use laravel::db::{self, values};
use serde_json::Value;
use uuid::Uuid;

/// `kind` nella forma `risorsa.fatto` (es. `person.created`); account e operazione vengono dal
/// contesto della transazione (`tenancy::begin_as`).
pub async fn emit(
    kind: &str,
    subject_table: &str,
    subject_id: Uuid,
    payload: Value,
) -> laravel::Result<()> {
    db::table("domain_event")
        .insert(values! {
            "type": kind,
            subject_table: subject_table,
            subject_id: subject_id,
            payload: payload,
        })
        .await?;
    Ok(())
}

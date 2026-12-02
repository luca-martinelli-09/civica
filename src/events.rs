//! Eventi di dominio ("succede qualcosa"): scritti nella stessa transazione della modifica,
//! così un evento esiste se e solo se la modifica è stata salvata. Li leggono webhook e automazioni.

use crate::sql::Fetch as _;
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
    crate::sql::query(
        "insert into domain_event (type, subject_table, subject_id, payload) values ($1, $2, $3, $4)",
    )
    .bind(kind)
    .bind(subject_table)
    .bind(subject_id)
    .bind(payload).exec()
    .await?;
    Ok(())
}

//! Eventi di dominio ("succede qualcosa"): scritti nella stessa transazione della modifica,
//! così un evento esiste se e solo se la modifica è stata salvata. Li leggono webhook e automazioni.

use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

/// `kind` nella forma `risorsa.fatto` (es. `person.created`); account e operazione vengono dal
/// contesto della transazione (`tenancy::begin_as`).
pub async fn emit(
    conn: &mut PgConnection,
    kind: &str,
    subject_table: &str,
    subject_id: Uuid,
    payload: Value,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "insert into domain_event (type, subject_table, subject_id, payload) values ($1, $2, $3, $4)",
    )
    .bind(kind)
    .bind(subject_table)
    .bind(subject_id)
    .bind(payload)
    .execute(conn)
    .await?;
    Ok(())
}

/// Come `emit`, nella transazione dell'ente di Laravel.
pub async fn record(
    kind: &str,
    subject_table: &str,
    subject_id: Uuid,
    payload: Value,
) -> laravel::Result<()> {
    let payload = laravel::db::Json(payload);
    laravel::db::query!(
        "insert into domain_event (type, subject_table, subject_id, payload)
         values ({kind}, {subject_table}, {subject_id}, {payload})"
    )
    .insert()
    .await?;
    Ok(())
}

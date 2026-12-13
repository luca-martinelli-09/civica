//! Le query di `http::handlers::platform_two_factor`, sulle tabelle della piattaforma.

use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::error::AppError;
use crate::sql::Fetch as _;

/// Segreto cifrato e conferma dell'operatore.
pub async fn load(operator_id: Uuid) -> laravel::Result<(Option<Vec<u8>>, bool)> {
    Ok(db::table("platform.operator")
        .select((
            "totp_secret_enc",
            db::raw!("totp_confirmed_at is not null").alias("confirmed"),
        ))
        .filter(col("id").eq(operator_id))
        .first::<(Option<Vec<u8>>, bool)>()
        .await?
        .ok_or(AppError::Unauthenticated)?)
}

/// Segna usato il passo del codice dell'app se è più nuovo dell'ultimo; 1 se valeva.
pub async fn use_step(operator_id: Uuid, step: i64) -> laravel::Result<u64> {
    db::table("platform.operator")
        .filter(
            col("id").eq(operator_id)
                & (col("totp_last_step").is_null() | col("totp_last_step").lt(step)),
        )
        .update(values! { totp_last_step: step })
        .await
}

/// Toglie il codice di recupero con questo hash; 1 se c'era.
pub async fn use_recovery(operator_id: Uuid, hash: String) -> laravel::Result<u64> {
    // SQL: il codice esce dall'array `jsonb` nella stessa istruzione che lo cerca
    crate::sql::query(
        "update platform.operator set recovery_code_hashes = recovery_code_hashes - $2
         where id = $1 and jsonb_exists(recovery_code_hashes, $2)",
    )
    .bind(operator_id)
    .bind(hash)
    .exec()
    .await
}

/// Chiude la sessione se è ancora nella fase data; 1 se l'ha chiusa.
pub async fn end_session(session: Uuid, stage: &str) -> laravel::Result<u64> {
    db::table("platform.operator_session")
        .filter(col("id").eq(session) & col("stage").eq(stage))
        .delete()
        .await
}

/// Salva il segreto cifrato, finché la verifica non è confermata.
pub async fn store_secret(operator_id: Uuid, enc: Vec<u8>) -> laravel::Result<()> {
    db::table("platform.operator")
        .filter(col("id").eq(operator_id) & col("totp_confirmed_at").is_null())
        .update(values! { totp_secret_enc: enc, totp_last_step: None::<i64> })
        .await?;
    Ok(())
}

/// Conferma la verifica coi nuovi hash dei codici di recupero, una volta sola; 1 se l'ha confermata.
pub async fn confirm(operator_id: Uuid, hashes: &[String]) -> laravel::Result<u64> {
    // SQL: conferma condizionata (una volta sola) con l'ora del database e array jsonb
    crate::sql::query(
        "update platform.operator
         set totp_confirmed_at = (now() at time zone 'utc'), recovery_code_hashes = $2
         where id = $1 and totp_confirmed_at is null",
    )
    .bind(operator_id)
    .bind(crate::sql::Jsonb(hashes))
    .exec()
    .await
}

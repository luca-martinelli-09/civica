//! I file degli enti (documenti delle persone, file dei beni, allegati delle spese, esportazioni,
//! file da importare, loghi) sul filesystem di Laravel (`laravel::storage`, disco `local` o, con
//! `FILESYSTEM_DISK=s3`, un bucket), fuori dal database. Sono sempre cifrati con la chiave dati
//! dell'ente: una copia del disco, come una del database, senza `MASTER_KEY` non si legge. Nel
//! database resta il percorso.

use uuid::Uuid;

use crate::crypto;
use crate::error::AppError;

/// Scrive un file nuovo dell'ente e ne restituisce il percorso, da salvare nella sua riga.
pub async fn put(tenant: Uuid, kind: &'static str, bytes: &[u8]) -> Result<String, AppError> {
    let path = format!("enti/{tenant}/{kind}/{}", crate::auth::new_token());
    let sealed = crypto::encrypt(&master().await?, tenant, &context(kind), bytes).await?;
    laravel::storage::put(&path, sealed).await?;
    Ok(path)
}

/// Il contenuto di un file dell'ente.
pub async fn get(tenant: Uuid, kind: &'static str, path: &str) -> Result<Vec<u8>, AppError> {
    let sealed = laravel::storage::get(path).await?;
    crypto::decrypt(&master().await?, tenant, &context(kind), &sealed).await
}

/// Toglie un file quando la transazione si conferma: se la richiesta fallisce il file resta, come
/// la riga che lo indica.
pub async fn forget(path: String) -> laravel::Result<()> {
    laravel::db::after_commit(async move || laravel::storage::delete(&path).await).await
}

async fn master() -> Result<crypto::MasterKey, AppError> {
    Ok(laravel::resolve::<crate::AppState>()
        .await?
        .master_key
        .clone())
}

fn context(kind: &str) -> String {
    format!("file.{kind}")
}

//! Le query di `http::handlers::public_access_recoveries`.

use laravel::db::{self, col, values};
use laravel::time::Timestamp;
use uuid::Uuid;

/// Chi chiede il recupero, la nuova email, fino a quando ci si oppone, opposta, completata.
pub type Recovery = (String, String, Timestamp, bool, bool);

/// La pratica dell'ente col link `objection_hash`.
pub async fn find(tenant_id: Uuid, objection_hash: Vec<u8>) -> laravel::Result<Option<Recovery>> {
    db::table("platform.access_recovery")
        .select((
            "representative_name",
            "new_admin_email",
            "wait_until",
            db::raw!("objected_at is not null").alias("objected"),
            db::raw!("completed_at is not null").alias("completed"),
        ))
        .filter(col("tenant_id").eq(tenant_id) & col("objection_hash").eq(objection_hash))
        .first()
        .await
}

/// Ferma la pratica ancora aperta: le righe cambiate.
pub async fn object(tenant_id: Uuid, objection_hash: Vec<u8>) -> laravel::Result<u64> {
    db::table("platform.access_recovery")
        .filter(
            col("tenant_id").eq(tenant_id)
                & col("objection_hash").eq(objection_hash)
                & col("objected_at").is_null()
                & col("completed_at").is_null(),
        )
        .update(values! { objected_at: db::raw!("now()") })
        .await
}

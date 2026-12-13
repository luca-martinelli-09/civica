//! Le query di `http::handlers::stripe_onboardings`.

use laravel::db::{self, col, values};
use uuid::Uuid;

/// L'entità giuridica esiste.
pub async fn entity_exists(entity: Uuid) -> laravel::Result<bool> {
    db::table("legal_entity")
        .filter(col("id").eq(entity))
        .exists()
        .await
}

/// L'account Stripe già registrato per l'entità dell'ente.
pub async fn account_of(tenant_id: Uuid, entity: Uuid) -> laravel::Result<Option<String>> {
    db::table("platform.stripe_account")
        .filter(col("tenant_id").eq(tenant_id) & col("legal_entity_id").eq(entity))
        .value("account_id")
        .await
}

/// Registra l'account Stripe dell'entità dell'ente.
pub async fn insert_account(account: &str, tenant_id: Uuid, entity: Uuid) -> laravel::Result<u64> {
    db::table("platform.stripe_account")
        .insert(values! {
            account_id: account,
            tenant_id: tenant_id,
            legal_entity_id: entity,
        })
        .await
}

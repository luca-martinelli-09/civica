//! Le query di `http::handlers::structure`.

use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::models;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct LegalForm {
    pub code: String,
    pub name: String,
    pub has_members: bool,
    pub can_be_ets: bool,
}

/// Le forme giuridiche della piattaforma, col nome nella lingua indicata («altro» in fondo).
pub async fn legal_forms(locale: &str) -> laravel::Result<Vec<LegalForm>> {
    db::table("platform.legal_form")
        .select(["code"])
        .add_select([models::name_in(locale).alias("name")])
        .add_select(["has_members", "can_be_ets"])
        .order_by(db::raw!("code = 'other'"))
        .order_by("name")
        .get()
        .await
}

/// Per ogni entità dell'ente collegata a Stripe, se può incassare.
pub async fn stripe_accounts() -> laravel::Result<Vec<(Uuid, bool)>> {
    // platform.stripe_account non ha la RLS: il join con legal_entity tiene solo l'ente
    db::table("platform.stripe_account as s")
        .join(
            "legal_entity as e",
            col("e.tenant_id").eq(col("s.tenant_id")) & col("e.id").eq(col("s.legal_entity_id")),
        )
        .select(["s.legal_entity_id", "s.charges_enabled"])
        .get()
        .await
}

/// I tipi di unità dell'ente (id, codice e nome nella lingua indicata), per nome.
pub async fn unit_types<T: db::FromRow>(locale: &str) -> laravel::Result<Vec<T>> {
    db::table("unit_type")
        .select(["id", "code"])
        .add_select([models::name_in(locale).alias("name")])
        .order_by("name")
        .get()
        .await
}

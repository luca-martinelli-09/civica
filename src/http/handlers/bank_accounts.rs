//! Conti attivi delle entità, per l'estratto conto e i giroconti.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use laravel::db::{self, col};

use crate::auth::CurrentAccount;
use crate::models::PaymentPolicy;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct BankAccount {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    /// `bank` o `cash`.
    pub kind: String,
    pub name: String,
}

/// Conti attivi delle entità: le banche dove importare l'estratto e tutti i conti per i
/// giroconti. Permesso `payment.record`.
#[utoipa::path(get, path = "/bank/accounts", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<BankAccount>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<BankAccount>>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let rows: Vec<(Uuid, Uuid, String, String)> = db::table("cash_account")
        .select(["id", "legal_entity_id", "kind", "name"])
        .filter(col("active").eq(true))
        .order_by("kind")
        .order_by("name")
        .get()
        .await?;
    Ok(Json(
        rows.into_iter()
            .map(|(id, legal_entity_id, kind, name)| BankAccount {
                id,
                legal_entity_id,
                kind,
                name,
            })
            .collect(),
    ))
}

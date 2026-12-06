//! Credito della persona verso le entità.

use crate::sql::Fetch as _;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::models::PaymentPolicy;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Credit {
    pub legal_entity_id: Uuid,
    pub entity_name: String,
    pub balance_cents: i64,
}

/// Credito della persona, per entità. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/credit", tag = "money", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Credit>)))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<Credit>>> {
    let person = person.id;
    current.authorize(PaymentPolicy::view_any, ()).await?;
    // SQL: join con l'entità e il saldo di ogni conto in una sola lettura
    let rows = crate::sql::query(
        "select a.legal_entity_id, e.name as entity_name,
                coalesce((select sum(x.amount_cents) from prepaid_entry x where x.prepaid_account_id = a.id), 0)::bigint as balance_cents
         from prepaid_account a join legal_entity e on e.tenant_id = a.tenant_id and e.id = a.legal_entity_id
         where a.person_id = $1 order by e.name",
    )
    .bind(person).all()
    .await?;
    Ok(Json(rows))
}

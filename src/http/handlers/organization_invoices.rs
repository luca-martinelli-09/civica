//! Fatture emesse a un'organizzazione.

use laravel::http::Json;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::invoices::Invoice;
use crate::auth::CurrentAccount;

/// Fatture emesse a un'organizzazione, dalle più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations/{organization}/invoices", tag = "money", params(("organization" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Invoice>)))]
pub async fn index(
    current: CurrentAccount,
    Params(organization): Params<Uuid>,
) -> laravel::Result<Json<Vec<Invoice>>> {
    crate::http::handlers::party_invoices::index(current, Params(organization)).await
}

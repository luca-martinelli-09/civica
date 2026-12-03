//! Fatture emesse a un'organizzazione.

use crate::sql::Fetch as _;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::invoices::Invoice;
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::{self, PaymentPolicy};

/// Fatture emesse a un'organizzazione, dalle più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations/{organization}/invoices", tag = "money", params(("organization" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Invoice>)))]
pub async fn index(
    current: CurrentAccount,
    Params(organization): Params<Uuid>,
) -> laravel::Result<Json<Vec<Invoice>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let name = models::Organization::find(organization)
        .await?
        .ok_or(AppError::NotFound)?
        .name;
    // il destinatario è copiato nel documento: si riconosce dal nome e dagli identificativi di allora
    // SQL: confronti sulle chiavi del jsonb del destinatario
    let rows = crate::sql::query(
        "select d.id, d.year || '/' || lpad(d.number::text, 4, '0') as number, d.issued_on, d.total_cents
         from fiscal_document d, organization o
         where d.kind = 'invoice' and o.id = $1
           and (d.recipient ->> 'vat_number' = o.vat_number or d.recipient ->> 'tax_code' = o.tax_code
                or d.recipient ->> 'name' = $2)
         order by d.issued_on desc, d.number desc",
    )
    .bind(organization)
    .bind(name).all()
    .await?;
    Ok(Json(rows))
}

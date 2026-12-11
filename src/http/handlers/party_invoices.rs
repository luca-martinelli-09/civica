//! Fatture emesse a un soggetto, persona o organizzazione.

use crate::sql::Fetch as _;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::invoices::Invoice;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};

/// Fatture emesse a una persona o a un'organizzazione e le loro note di credito elettroniche, dalle
/// più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/parties/{party}/invoices", tag = "money", params(("party" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Invoice>), (status = 404, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    Params(party): Params<Uuid>,
) -> laravel::Result<Json<Vec<Invoice>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    models::Party::find(party)
        .await?
        .ok_or(AppError::NotFound)?;
    // le fatture di prima dell'anagrafica unica non hanno il soggetto: si riconoscono dalla copia
    // del destinatario (nome e identificativi di allora), solo per le organizzazioni
    // SQL: confronti sulle chiavi del jsonb del destinatario
    let rows = crate::sql::query(
        "select d.id, d.kind, case d.kind when 'invoice' then '' else 'NC' end || d.year || '/' || lpad(d.number::text, greatest(4, length(d.number::text)), '0') as number,
                d.issued_on, abs(d.total_cents) as total_cents
         from fiscal_document d
         left join organization o on o.id = $1
         where (d.kind = 'invoice' or (d.kind = 'credit_note' and d.series = $2))
           and (d.recipient_party_id = $1
                or (d.recipient_party_id is null and o.id is not null
                    and (d.recipient ->> 'vat_number' = o.vat_number or d.recipient ->> 'tax_code' = o.tax_code
                         or d.recipient ->> 'name' = o.name)))
         order by d.issued_on desc, d.number desc",
    )
    .bind(party)
    .bind(crate::actions::invoices::CREDIT_NOTE_SERIES)
    .all()
    .await?;
    Ok(Json(rows))
}

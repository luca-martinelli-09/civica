//! Le query di `http::handlers::portal_fiscal_documents`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Se il documento fiscale è della famiglia: pagato da una delle persone, o tutto su addebiti loro.
/// Un incasso che copre anche altri porterebbe nel PDF i dati di chi non è della famiglia.
pub async fn belongs_to(document: Uuid, people: &[Uuid]) -> laravel::Result<bool> {
    // SQL: chi ha pagato o di chi sono gli addebiti, con `exists` annidati e l'array della famiglia
    crate::sql::query(
        "select exists (
             select 1 from fiscal_document d join payment p on p.tenant_id = d.tenant_id and p.id = d.payment_id
             where d.id = $1 and (p.payer_person_id = any($2)
                   or exists (select 1 from payment_allocation pa where pa.payment_id = p.id)
                      and not exists (select 1 from payment_allocation pa
                              join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
                              join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
                              where pa.payment_id = p.id and (c.person_id is null or c.person_id <> all($2)))))",
    )
    .bind(document)
    .bind(people).scalar_one()
    .await
}

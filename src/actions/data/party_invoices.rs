//! Le query di `http::handlers::party_invoices`.

use uuid::Uuid;

use crate::actions::invoices::Invoice;
use crate::sql::Fetch as _;

/// Fatture e note di credito elettroniche emesse al soggetto, dalle più recenti.
pub async fn list(party: Uuid) -> laravel::Result<Vec<Invoice>> {
    // le fatture di prima dell'anagrafica unica non hanno il soggetto: si riconoscono dalla copia
    // del destinatario (nome e identificativi di allora), solo per le organizzazioni
    // SQL: confronti sulle chiavi del jsonb del destinatario
    crate::sql::query(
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
    .await
}

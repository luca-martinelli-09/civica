//! Le query di `http::handlers::public_documents`.

use chrono::NaiveDate;

use crate::sql::Fetch as _;

/// Il documento col codice di verifica: tipo, titolo, data, chi l'ha emesso e importo.
pub async fn find(
    code: &str,
) -> laravel::Result<Option<(String, String, NaiveDate, String, Option<i64>)>> {
    // SQL: `union all` di documenti fiscali e documenti emessi
    crate::sql::query(
        "select d.kind, case d.kind when 'credit_note' then 'Nota di credito n. '
                                    when 'donation_receipt' then 'Ricevuta di erogazione liberale n. '
                                    else 'Ricevuta n. ' end
                    || document_label(d.series, d.year, d.number)
                    || case when exists (select 1 from fiscal_document c where c.tenant_id = d.tenant_id
                                           and c.kind = 'credit_note' and c.related_document_id = d.id)
                            then ' (stornata, anche in parte)' else '' end, d.issued_on,
                coalesce(d.issuer ->> 'name', ''), d.total_cents
         from fiscal_document d where d.verification_code = $1
         union all
         select 'document', t.name, ((d.issued_at at time zone 'UTC') at time zone 'Europe/Rome')::date,
                coalesce(d.data -> 'org' ->> 'name', ''), null
         from issued_document d join document_template t on t.tenant_id = d.tenant_id and t.id = d.document_template_id
         where d.verification_code = $1",
    )
    .bind(code)
    .optional()
    .await
}

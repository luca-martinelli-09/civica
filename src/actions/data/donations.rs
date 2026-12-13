//! Le query di `http::handlers::donations`.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::sql::Fetch as _;

/// La regola di detraibilità (codice e dicitura) che vale per l'entità quel giorno: ETS prima di
/// ASD.
pub async fn deduction_rule(
    entity: Uuid,
    day: NaiveDate,
) -> laravel::Result<Option<(String, String)>> {
    // SQL: registrazioni dell'entità fra quelle richieste dalla regola (contenimento nell'array jsonb)
    crate::sql::query(
        "select r.code, r.wording from platform.tax_rule r
         where r.code in ('donation_ets', 'donation_asd')
           and r.valid_from <= $2 and (r.valid_to is null or r.valid_to >= $2)
           and exists (select 1 from legal_entity_registration g
                       where g.legal_entity_id = $1 and r.requires_registration @> jsonb_build_array(g.registry)
                         and (g.since is null or g.since <= $2) and (g.until is null or g.until >= $2))
         order by r.code = 'donation_ets' desc limit 1",
    )
    .bind(entity)
    .bind(day).optional()
    .await
}

/// Il numero successivo delle ricevute per erogazione liberale dell'entità nell'anno.
pub async fn next_number(entity: Uuid, year: i16) -> laravel::Result<i32> {
    // SQL: il numero successivo della serie da `next_document_number`, un upsert atomico
    crate::sql::query("select next_document_number($1, 'donation_receipt', '', $2)")
        .bind(entity)
        .bind(year)
        .scalar_one()
        .await
}

//! Le query di `http::handlers::organization_duplicates`.

use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(sqlx::FromRow)]
pub struct PairRow {
    pub a: Uuid,
    pub b: Uuid,
    pub reason: String,
}

/// Le prime 50 coppie di organizzazioni con lo stesso codice fiscale o la stessa partita IVA.
pub async fn pairs() -> laravel::Result<Vec<PairRow>> {
    // SQL: CTE con le chiavi normalizzate (`regexp_replace`) e autojoin
    crate::sql::query(
        "with o as (
             select id, nullif(upper(regexp_replace(tax_code, '\\s', '', 'g')), '') as cf,
                    nullif(regexp_replace(upper(regexp_replace(vat_number, '[^0-9A-Za-z]', '', 'g')), '^IT', ''), '') as vat
               from organization where deleted_at is null and merged_into_organization_id is null)
         select x.id as a, y.id as b,
                case when x.cf = y.cf then 'tax_code' else 'vat_number' end as reason
           from o x join o y on x.id < y.id
          where x.cf = y.cf or x.vat = y.vat or x.cf = y.vat or x.vat = y.cf
          order by 1, 2
          limit 50",
    )
    .all()
    .await
}

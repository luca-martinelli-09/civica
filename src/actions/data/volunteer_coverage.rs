//! Le query di `http::handlers::volunteer_coverage`.

use crate::sql::Fetch as _;

/// I volontari di oggi e se una polizza valida oggi li copre.
pub async fn coverage() -> laravel::Result<(i64, bool)> {
    // SQL: `union all` con `count(distinct)` e la ricerca nell'array jsonb delle coperture
    crate::sql::query(
        "select (select count(distinct person_id) from (
                    select r.person_id from person_relationship r
                    join relationship_type t on t.tenant_id = r.tenant_id and t.id = r.relationship_type_id
                    where t.code = 'volontario' and r.valid_from <= (now() at time zone 'Europe/Rome')::date
                      and (r.valid_to is null or r.valid_to >= (now() at time zone 'Europe/Rome')::date)
                    union all
                    select g.person_id from engagement g
                    where g.classification = 'volunteer' and g.valid_from <= (now() at time zone 'Europe/Rome')::date
                      and (g.valid_to is null or g.valid_to >= (now() at time zone 'Europe/Rome')::date)) v),
                exists (select 1 from insurance_policy where covers @> jsonb_build_array('volunteers')
                        and valid_from <= (now() at time zone 'Europe/Rome')::date and valid_to >= (now() at time zone 'Europe/Rome')::date)",
    )
    .one()
    .await
}

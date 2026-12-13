//! Le query di `http::handlers::staff_thresholds`.

use uuid::Uuid;

use crate::sql::Fetch as _;

/// Per ogni collaboratore del lavoro sportivo attivo nell'anno: persona, nome, compensi da questo
/// ente e quelli dichiarati presso altri enti (assenti se non dichiarati).
pub async fn compensations_of_year(
    year: i32,
) -> laravel::Result<Vec<(Uuid, String, i64, Option<i64>)>> {
    // SQL: somme con `filter` per anno e la dichiarazione in sottoquery, raggruppate per persona
    crate::sql::query(
        "select g.person_id, p.first_name || ' ' || p.last_name,
                coalesce(sum(c.amount_cents) filter (where extract(year from c.period_end) = $1), 0)::bigint,
                (select d.other_entities_cents from compensation_declaration d where d.person_id = g.person_id and d.year = $1)
         from engagement g join person p on p.tenant_id = g.tenant_id and p.id = g.person_id
         left join compensation c on c.tenant_id = g.tenant_id and c.engagement_id = g.id
         where g.classification = 'sport_work'
           and g.valid_from <= make_date($1, 12, 31) and (g.valid_to is null or g.valid_to >= make_date($1, 1, 1))
         group by g.person_id, p.first_name, p.last_name
         order by p.last_name, p.first_name",
    )
    .bind(year).all()
    .await
}

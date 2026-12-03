//! Soglie del lavoro sportivo (5.000 e 15.000 € l'anno, compresi i compensi dichiarati presso
//! altri enti) come avvisi, mai blocchi [S].

use crate::http::Query;
use crate::sql::Fetch as _;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::models::StaffPolicy;

/// Soglie del lavoro sportivo (D.Lgs. 36/2021): sopra 5.000 € i contributi, sopra 15.000 € le
/// imposte. Da far rivedere a un commercialista [S].
pub const THRESHOLDS: [i64; 2] = [500_000, 1_500_000];

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ThresholdRow {
    pub person_id: Uuid,
    pub person_name: String,
    /// Compensi di lavoro sportivo da questo ente nell'anno.
    pub ours_cents: i64,
    /// Dichiarati dal collaboratore presso altri enti.
    pub others_cents: i64,
    pub declared: bool,
    pub total_cents: i64,
    /// La soglia superata (5.000 o 15.000 €), se c'è.
    pub crossed_cents: Option<i64>,
    /// La prossima soglia è a meno del 20%.
    pub near_cents: Option<i64>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct YearQuery {
    pub year: i32,
}

/// I collaboratori del lavoro sportivo con i compensi dell'anno rispetto alle soglie: avvisi per
/// chi è vicino o oltre, nessun blocco. Permesso `person.read`.
#[utoipa::path(get, path = "/staff-thresholds", tag = "staff", params(YearQuery), security(("session" = [])),
    responses((status = 200, body = Vec<ThresholdRow>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<YearQuery>,
) -> laravel::Result<Json<Vec<ThresholdRow>>> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    // SQL: somme con `filter` per anno e la dichiarazione in sottoquery, raggruppate per persona
    let rows: Vec<(Uuid, String, i64, Option<i64>)> = crate::sql::query(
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
    .bind(q.year).all()
    .await?;
    Ok(Json(
        rows.into_iter()
            .map(|(person_id, person_name, ours, others)| {
                let total = ours + others.unwrap_or(0);
                let crossed = THRESHOLDS.iter().rev().find(|t| total > **t).copied();
                let next = THRESHOLDS.iter().find(|t| total <= **t).copied();
                ThresholdRow {
                    person_id,
                    person_name,
                    ours_cents: ours,
                    others_cents: others.unwrap_or(0),
                    declared: others.is_some(),
                    total_cents: total,
                    crossed_cents: crossed,
                    near_cents: next.filter(|t| total * 10 >= t * 8),
                }
            })
            .collect(),
    ))
}

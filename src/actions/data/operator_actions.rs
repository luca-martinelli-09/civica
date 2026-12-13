//! Le query di `http::handlers::operator_actions`.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::pagination::{FilterChoice, PageQuery};
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OperatorAction {
    pub id: Uuid,
    pub operator_id: Uuid,
    pub operator_name: String,
    /// `tenant.create`, `tenant.archive`, `operator.invite`, `profile.password`…
    pub action: String,
    /// `tenant`, `operator`, `access_recovery`, `session`.
    pub target_type: Option<String>,
    pub target_id: Option<Uuid>,
    /// Il nome dell'oggetto, se c'è ancora (ente o operatore).
    pub target_name: Option<String>,
    /// I dettagli dell'azione (prima e dopo, indirizzo…), senza segreti.
    pub details: serde_json::Value,
    pub ip: Option<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub at: DateTime<Utc>,
}

const COLUMNS: &str = "a.id, a.operator_id, o.name as operator_name, a.action, a.target_type,
    a.target_id, coalesce(t.name, tgt.name) as target_name, a.details, a.ip, a.at";
const FROM: &str = "platform.operator_action a
    join platform.operator o on o.id = a.operator_id
    left join platform.tenant t on a.target_type = 'tenant' and t.id = a.target_id
    left join platform.operator tgt on a.target_type = 'operator' and tgt.id = a.target_id";

/// Le ultime azioni su un oggetto, dalle più recenti.
pub async fn recent(target: (&str, Uuid), limit: i64) -> laravel::Result<Vec<OperatorAction>> {
    // SQL: join con gli operatori e i nomi degli oggetti
    crate::sql::query_built(&format!(
        "select {COLUMNS} from {FROM}
         where a.target_type = $1 and a.target_id = $2
         order by a.at desc, a.id desc limit $3"
    ))
    .bind(target.0)
    .bind(target.1)
    .bind(limit)
    .all()
    .await
}

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: OperatorAction,
    total: i64,
}

/// Una pagina delle azioni coi filtri facoltativi, dalle più recenti, col numero di tutte.
pub async fn page(
    page: &PageQuery,
    operator: Option<Uuid>,
    action: Option<&str>,
    target_type: Option<&str>,
    target_id: Option<Uuid>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
) -> laravel::Result<(Vec<OperatorAction>, i64)> {
    // SQL: filtri facoltativi, il giorno italiano, conteggio a finestra
    let (rows, total) = page
        .fetch(
            |limit, offset| {
                crate::sql::query_built(&format!(
                    "select {COLUMNS}, count(*) over () as total from {FROM}
                     where ($1::uuid is null or a.operator_id = $1)
                       and ($2::text is null or a.action = $2 or starts_with(a.action, $2 || '.'))
                       and ($3::text is null or a.target_type = $3)
                       and ($4::uuid is null or a.target_id = $4)
                       and ($5::date is null or ((a.at at time zone 'UTC') at time zone 'Europe/Rome')::date >= $5)
                       and ($6::date is null or ((a.at at time zone 'UTC') at time zone 'Europe/Rome')::date <= $6)
                     order by a.at desc, a.id desc limit $7 offset $8"
                ))
                .bind(operator)
                .bind(action)
                .bind(target_type)
                .bind(target_id)
                .bind(from)
                .bind(to)
                .bind(limit)
                .bind(offset)
            },
            |r: &Counted| r.total,
        )
        .await?;
    Ok((rows.into_iter().map(|c| c.row).collect(), total))
}

/// Gli operatori, anche gli eliminati, per nome.
pub async fn operators() -> laravel::Result<Vec<FilterChoice>> {
    // SQL: tabella della piattaforma, che non ha modelli
    crate::sql::query("select id, name from platform.operator order by lower(name), id")
        .all()
        .await
}

/// Le azioni presenti nel registro.
pub async fn actions() -> laravel::Result<Vec<String>> {
    // SQL: `distinct` sulle azioni, tabella della piattaforma
    let actions: Vec<(String,)> =
        crate::sql::query("select distinct action from platform.operator_action order by action")
            .all()
            .await?;
    Ok(actions.into_iter().map(|(a,)| a).collect())
}

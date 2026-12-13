//! Il registro delle azioni degli operatori della console (`platform.operator_action`): chi ha
//! fatto cosa, su quale ente o operatore, da quale IP. Lo scrive `actions::console::record`.

use crate::http::Query;
use chrono::{DateTime, Utc};
use laravel::http::Json;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::Operator;
use crate::error::ErrorBody;
use crate::pagination::{FilterChoice, PageQuery};
use crate::sql::Fetch as _;
use crate::support::time::to_naive;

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
pub(crate) async fn recent(
    target: (&str, Uuid),
    limit: i64,
) -> laravel::Result<Vec<OperatorAction>> {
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

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OperatorActionQuery {
    /// L'operatore che ha agito.
    #[param(nullable)]
    pub operator: Option<Uuid>,
    /// Il tipo di azione, o la sua famiglia (`tenant` per tutte le `tenant.*`).
    #[param(nullable)]
    pub action: Option<String>,
    /// `tenant`, `operator`, `access_recovery`, `session`.
    #[param(nullable)]
    pub target_type: Option<String>,
    #[param(nullable)]
    pub target_id: Option<Uuid>,
    /// Dal giorno (italiano).
    #[param(nullable, value_type = Option<chrono::NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    /// Fino al giorno (italiano).
    #[param(nullable, value_type = Option<chrono::NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
}

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: OperatorAction,
    total: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OperatorActionPage {
    pub items: Vec<OperatorAction>,
    /// Righe in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// Gli operatori, per il filtro (anche gli eliminati, che restano nello storico).
    pub operators: Vec<FilterChoice>,
    /// Le azioni presenti nel registro, per il filtro.
    pub actions: Vec<String>,
}

/// Le azioni degli operatori, dalle più recenti, a pagine e coi filtri.
#[utoipa::path(get, path = "/platform/operator-actions", tag = "platform",
    params(OperatorActionQuery, PageQuery),
    responses((status = 200, body = OperatorActionPage), (status = 401, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    _operator: Operator,
    Query(q): Query<OperatorActionQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<OperatorActionPage>> {
    let action = q.action.as_deref().filter(|a| !a.is_empty());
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
                .bind(q.operator)
                .bind(action)
                .bind(q.target_type.as_deref().filter(|s| !s.is_empty()))
                .bind(q.target_id)
                .bind(q.from.map(to_naive))
                .bind(q.to.map(to_naive))
                .bind(limit)
                .bind(offset)
            },
            |r: &Counted| r.total,
        )
        .await?;
    let operators: Vec<FilterChoice> =
        crate::sql::query("select id, name from platform.operator order by lower(name), id")
            .all()
            .await?;
    // SQL: `distinct` sulle azioni, tabella della piattaforma
    let actions: Vec<(String,)> =
        crate::sql::query("select distinct action from platform.operator_action order by action")
            .all()
            .await?;
    Ok(Json(OperatorActionPage {
        items: rows.into_iter().map(|c| c.row).collect(),
        total,
        page: page.page(),
        per_page: page.per_page(),
        operators,
        actions: actions.into_iter().map(|(a,)| a).collect(),
    }))
}

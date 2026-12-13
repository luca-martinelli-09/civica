//! Le query di `http::handlers::inventory_sessions`.

use chrono::{DateTime, Utc};
use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::error::AppError;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Session {
    pub id: Uuid,
    pub location: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub started_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub closed_at: Option<DateTime<Utc>>,
    pub note: Option<String>,
    pub checked: i64,
}

const SESSIONS: &str = "select s.id, s.location, s.started_at, s.closed_at, s.note,
        (select count(*) from inventory_check c where c.session_id = s.id and c.result <> 'missing') as checked
     from inventory_session s";

/// I giri di inventario, dal più recente.
pub async fn list() -> laravel::Result<Vec<Session>> {
    // SQL: i letti contati in una sottoquery, date del contratto
    crate::sql::query_built(&format!("{SESSIONS} order by s.started_at desc"))
        .all()
        .await
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct StocktakeLine {
    pub asset_id: Option<Uuid>,
    pub code: String,
    pub name: Option<String>,
    /// Dove risulta registrato.
    pub location: Option<String>,
    pub condition: Option<String>,
    /// `found`, `changed`, `missing`, `unregistered`, `on_loan` (atteso altrove: in consegna) o
    /// `pending` (non ancora letto).
    pub result: String,
    /// Condizione vista al controllo.
    pub seen_condition: Option<String>,
    pub holder_name: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct StocktakeDetail {
    pub session: Session,
    pub lines: Vec<StocktakeLine>,
}

/// Attesi nell'ubicazione (letti o no) e letti che non erano attesi. Un bene in consegna non è
/// atteso nell'armadio.
const LINES: &str = "with s as (select * from inventory_session where id = $1),
     expected as (
         select a.id from asset a, s where a.location = s.location and a.disposed_on is null)
     select a.id as asset_id, a.code, a.name, a.location, a.condition,
            coalesce(c.result,
                     case when l.id is not null then 'on_loan' when s.closed_at is not null then 'missing' else 'pending' end) as result,
            c.condition as seen_condition,
            coalesce(p.first_name || ' ' || p.last_name, o.name) as holder_name
     from s cross join asset a
     left join inventory_check c on c.session_id = s.id and c.asset_id = a.id
     left join asset_loan l on l.tenant_id = a.tenant_id and l.asset_id = a.id and l.returned_on is null
     left join person p on p.tenant_id = l.tenant_id and p.id = l.person_id
     left join organization o on o.tenant_id = l.tenant_id and o.id = l.organization_id
     where a.id in (select id from expected) or c.id is not null
     union all
     select null, c.code, null, null, null, c.result, c.condition, null
     from inventory_check c, s where c.session_id = s.id and c.asset_id is null
     order by 1 nulls last, 2";

/// Il giro con le sue righe; 404 se non c'è.
pub async fn detail(id: Uuid) -> Result<StocktakeDetail, AppError> {
    // SQL: come l'elenco (`SESSIONS`)
    let session: Session = crate::sql::query_built(&format!("{SESSIONS} where s.id = $1"))
        .bind(id)
        .optional()
        .await?
        .ok_or(AppError::NotFound)?;
    // SQL: attesi e letti da una CTE, con l'unione dei letti non registrati
    let lines = crate::sql::query(LINES).bind(id).all().await?;
    Ok(StocktakeDetail { session, lines })
}

/// Scrive come mancanti i beni attesi nell'ubicazione, non letti e non in consegna.
pub async fn mark_missing(id: Uuid, location: &str) -> laravel::Result<u64> {
    // SQL: `insert … select` dei beni attesi e non letti
    crate::sql::query(
        "insert into inventory_check (session_id, asset_id, code, result)
         select $1, a.id, a.code, 'missing' from asset a
         where a.location = $2 and a.disposed_on is null
           and not exists (select 1 from inventory_check c where c.session_id = $1 and c.asset_id = a.id)
           and not exists (select 1 from asset_loan l where l.asset_id = a.id and l.returned_on is null)",
    )
    .bind(id)
    .bind(location)
    .exec()
    .await
}

/// Porta nell'ubicazione del giro, con la condizione vista, i beni cambiati.
pub async fn apply_changes(id: Uuid, location: &str) -> laravel::Result<u64> {
    // SQL: `update … from` dei beni cambiati, con la condizione vista
    crate::sql::query(
        "update asset a set location = $2, condition = coalesce(c.condition, a.condition)
         from inventory_check c where c.session_id = $1 and c.asset_id = a.id and c.result = 'changed'",
    )
    .bind(id)
    .bind(location)
    .exec()
    .await
}

/// Il nome di chi ha fatto il giro.
pub async fn operator(id: Uuid) -> laravel::Result<Option<String>> {
    db::table("inventory_session as s")
        .join("account as a", col("a.id").eq(col("s.by_account_id")))
        .join("person as p", col("p.id").eq(col("a.person_id")))
        .select([db::raw!("p.first_name || ' ' || p.last_name").alias("name")])
        .filter(col("s.id").eq(id))
        .first()
        .await
}

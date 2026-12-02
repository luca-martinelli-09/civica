//! Inventario periodico (analisi M16): un giro per ubicazione (l'armadio A), i beni attesi lì,
//! la lettura dei QR col telefono e le differenze: trovato, mancante, cambiato (registrato
//! altrove o in un'altra condizione), non registrato. Alla chiusura i mancanti restano scritti e,
//! se si vuole, ubicazione e condizione dei cambiati si aggiornano. Il verbale si scarica.
//! Permesso `inventory.manage`.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use axum::response::Response;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{INVENTORY_MANAGE, PERSON_READ};
use crate::tabular::{Cell, FileFormat, Table};

fn invalid(why: impl Into<String>) -> AppError {
    AppError::AssetInvalid(why.into())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Session {
    pub id: Uuid,
    pub location: String,
    pub started_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
    pub note: Option<String>,
    pub checked: i64,
}

const SESSIONS: &str = "select s.id, s.location, s.started_at, s.closed_at, s.note,
        (select count(*) from inventory_check c where c.session_id = s.id and c.result <> 'missing') as checked
     from inventory_session s";

/// I giri di inventario, dal più recente. Permesso `person.read`.
#[utoipa::path(get, path = "/inventory-sessions", tag = "inventory", security(("session" = [])),
    responses((status = 200, body = Vec<Session>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<Session>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let rows = sqlx::query_as(&format!("{SESSIONS} order by s.started_at desc"))
        .fetch_all(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct SessionInput {
    pub location: String,
    pub note: Option<String>,
}

/// Comincia un giro di inventario in un'ubicazione. Permesso `inventory.manage`.
#[utoipa::path(post, path = "/inventory-sessions", tag = "inventory", request_body = SessionInput,
    security(("session" = [])),
    responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn start(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(s): Json<SessionInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    if s.location.trim().is_empty() {
        return Err(invalid("ubicazione"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, INVENTORY_MANAGE).await?;
    let id: Uuid = sqlx::query_scalar(
        "insert into inventory_session (location, note, by_account_id) values ($1, $2, $3) returning id",
    )
    .bind(s.location.trim())
    .bind(s.note.as_deref().map(str::trim).filter(|n| !n.is_empty()))
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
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

async fn detail_of(conn: &mut sqlx::PgConnection, id: Uuid) -> Result<StocktakeDetail, AppError> {
    let session: Session = sqlx::query_as(&format!("{SESSIONS} where s.id = $1"))
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(AppError::NotFound)?;
    let lines = sqlx::query_as(LINES).bind(id).fetch_all(conn).await?;
    Ok(StocktakeDetail { session, lines })
}

/// Il giro: attesi, letti e differenze. Permesso `person.read`.
#[utoipa::path(get, path = "/inventory-sessions/{id}", tag = "inventory", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = StocktakeDetail), (status = 404, body = ErrorBody)))]
pub async fn detail(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<StocktakeDetail>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let d = detail_of(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(d))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct StocktakeScan {
    /// Il codice del bene, o l'indirizzo letto dal QR (`…/inventario/codice/STR-0001`).
    pub code: String,
    /// Condizione vista; assente = quella registrata.
    pub condition: Option<String>,
}

/// Il codice dal testo letto: l'ultimo pezzo dell'indirizzo del QR, o il codice scritto.
fn code_of(read: &str) -> String {
    read.trim()
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_uppercase()
}

/// Registra un bene letto nel giro: trovato, cambiato (registrato altrove o in altra
/// condizione) o non registrato. Leggerlo di nuovo aggiorna la riga. Permesso
/// `inventory.manage`.
#[utoipa::path(post, path = "/inventory-sessions/{id}/scan", tag = "inventory", params(("id" = Uuid, Path)),
    request_body = StocktakeScan, security(("session" = [])),
    responses((status = 200, body = StocktakeLine), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn scan(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(s): Json<StocktakeScan>,
) -> Result<Json<StocktakeLine>, AppError> {
    let code = code_of(&s.code);
    if code.is_empty() {
        return Err(invalid("codice"));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, INVENTORY_MANAGE).await?;
    let location: String = sqlx::query_scalar(
        "select location from inventory_session where id = $1 and closed_at is null",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| invalid("il giro è chiuso"))?;
    if let Some(c) = &s.condition
        && !crate::inventory::in_list(&mut tx, "asset_conditions", c).await?
    {
        return Err(invalid("condizione fuori dall'elenco"));
    }
    let asset: Option<(Uuid, String, Option<String>, String)> =
        sqlx::query_as("select id, name, location, condition from asset where code = $1")
            .bind(&code)
            .fetch_optional(&mut *tx)
            .await?;
    let (asset_id, name, registered, condition, result) = match asset {
        Some((asset, name, at, condition)) => {
            let seen = s.condition.clone().unwrap_or_else(|| condition.clone());
            let result = if at.as_deref() == Some(location.as_str()) && seen == condition {
                "found"
            } else {
                "changed"
            };
            (Some(asset), Some(name), at, Some(condition), result)
        }
        None => (None, None, None, None, "unregistered"),
    };
    sqlx::query(
        "insert into inventory_check (session_id, asset_id, code, result, condition) values ($1, $2, $3, $4, $5)
         on conflict (tenant_id, session_id, code) do update
         set result = excluded.result, condition = excluded.condition, at = now()",
    )
    .bind(id)
    .bind(asset_id)
    .bind(&code)
    .bind(result)
    .bind(s.condition.as_ref().or(condition.as_ref()))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(StocktakeLine {
        asset_id,
        code,
        name,
        location: registered,
        condition: condition.clone(),
        result: result.into(),
        seen_condition: s.condition.or(condition),
        holder_name: None,
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CloseInput {
    /// Porta nell'ubicazione del giro (e alla condizione vista) i beni trovati qui ma
    /// registrati altrove.
    #[serde(default)]
    pub apply_changes: bool,
}

/// Chiude il giro: i beni attesi e non letti (e non in consegna) restano scritti come mancanti.
/// Permesso `inventory.manage`.
#[utoipa::path(post, path = "/inventory-sessions/{id}/close", tag = "inventory", params(("id" = Uuid, Path)),
    request_body = CloseInput, security(("session" = [])),
    responses((status = 200, body = StocktakeDetail), (status = 404, body = ErrorBody)))]
pub async fn close(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(c): Json<CloseInput>,
) -> Result<Json<StocktakeDetail>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, INVENTORY_MANAGE).await?;
    let location: String = sqlx::query_scalar(
        "update inventory_session set closed_at = now() where id = $1 and closed_at is null returning location",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    sqlx::query(
        "insert into inventory_check (session_id, asset_id, code, result)
         select $1, a.id, a.code, 'missing' from asset a
         where a.location = $2 and a.disposed_on is null
           and not exists (select 1 from inventory_check c where c.session_id = $1 and c.asset_id = a.id)
           and not exists (select 1 from asset_loan l where l.asset_id = a.id and l.returned_on is null)",
    )
    .bind(id)
    .bind(&location)
    .execute(&mut *tx)
    .await?;
    if c.apply_changes {
        sqlx::query(
            "update asset a set location = $2, condition = coalesce(c.condition, a.condition)
             from inventory_check c where c.session_id = $1 and c.asset_id = a.id and c.result = 'changed'",
        )
        .bind(id)
        .bind(&location)
        .execute(&mut *tx)
        .await?;
    }
    let d = detail_of(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(d))
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct ReportQuery {
    /// `pdf` (predefinito), `csv` o `xlsx`.
    #[param(inline)]
    pub format: Option<FileFormat>,
}

/// Il verbale del giro: ogni bene atteso o letto col suo esito. Permesso `person.read`.
#[utoipa::path(get, path = "/inventory-sessions/{id}/report", tag = "inventory", params(("id" = Uuid, Path), ReportQuery),
    security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream")))]
pub async fn report(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Query(q): Query<ReportQuery>,
) -> Result<Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let d = detail_of(&mut tx, id).await?;
    let conditions: std::collections::HashMap<String, String> = sqlx::query_as(
        "select i.code, coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') from option_item i
         join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id where l.code = 'asset_conditions'",
    )
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .collect();
    let operator: Option<String> = sqlx::query_scalar(
        "select p.first_name || ' ' || p.last_name from inventory_session s
         join account a on a.tenant_id = s.tenant_id and a.id = s.by_account_id
         join person p on p.tenant_id = a.tenant_id and p.id = a.person_id where s.id = $1",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    tx.commit().await?;
    let signers = [
        format!("Ha fatto il giro: {}", operator.unwrap_or_default()),
        "Il responsabile dell'inventario".to_owned(),
    ];
    let label = |r: &str| match r {
        "found" => "Trovato",
        "changed" => "Cambiato",
        "missing" => "Mancante",
        "unregistered" => "Non registrato",
        "on_loan" => "In consegna",
        _ => "Da controllare",
    };
    let rows = d
        .lines
        .into_iter()
        .map(|l| {
            vec![
                Cell::Text(l.code),
                l.name.into(),
                l.location.into(),
                Cell::Text(label(&l.result).into()),
                l.seen_condition
                    .map(|c| conditions.get(&c).cloned().unwrap_or(c))
                    .into(),
                l.holder_name.into(),
            ]
        })
        .collect();
    Table {
        name: format!("inventario-{}", d.session.started_at.format("%Y-%m-%d")),
        headers: [
            "Codice",
            "Bene",
            "Registrato in",
            "Esito",
            "Condizione",
            "In consegna a",
        ]
        .map(String::from)
        .to_vec(),
        rows,
        archival: false,
    }
    .download_signed(
        q.format.unwrap_or(FileFormat::Pdf),
        state.pdf_service.as_deref(),
        &format!(
            "Verbale di inventario · {} · {}",
            d.session.location,
            d.session.started_at.format("%d/%m/%Y")
        ),
        &signers,
    )
    .await
}

#[cfg(test)]
mod tests {
    #[test]
    fn codice_dal_qr_o_scritto() {
        assert_eq!(
            super::code_of("https://ente.example.org/inventario/codice/str-0001"),
            "STR-0001"
        );
        assert_eq!(super::code_of(" cla-0002 "), "CLA-0002");
        assert_eq!(
            super::code_of("http://x/inventario/codice/STR-0003/"),
            "STR-0003"
        );
    }
}

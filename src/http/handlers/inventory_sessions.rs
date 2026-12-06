//! Inventario periodico (analisi M16): un giro per ubicazione (l'armadio A), i beni attesi lì,
//! la lettura dei QR col telefono e le differenze: trovato, mancante, cambiato (registrato
//! altrove o in un'altra condizione), non registrato. Alla chiusura i mancanti restano scritti e,
//! se si vuole, ubicazione e condizione dei cambiati si aggiornano. Il verbale si scarica.
//! Permesso `inventory.manage`.

use crate::http::Query;
use crate::http::Valid;
use crate::sql::Fetch as _;
use axum::response::Response;
use chrono::{DateTime, Utc};
use laravel::http::{Created, Json};
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use laravel::db::{self, col};
use laravel::model::{create, row, update};

use crate::AppState;
use crate::actions::inventory::{in_list, invalid};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{Asset, InventoryCheck, InventoryPolicy, InventorySession};
use crate::tabular::{Cell, FileFormat, Table};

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

/// I giri di inventario, dal più recente. Permesso `person.read`.
#[utoipa::path(get, path = "/inventory-sessions", tag = "inventory", security(("session" = [])),
    responses((status = 200, body = Vec<Session>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Session>>> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    // SQL: i letti contati in una sottoquery, date del contratto
    let rows = crate::sql::query_built(&format!("{SESSIONS} order by s.started_at desc"))
        .all()
        .await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct SessionInput {
    pub location: String,
    pub note: Option<String>,
}

/// Comincia un giro di inventario in un'ubicazione. Permesso `inventory.manage`.
#[utoipa::path(post, path = "/inventory-sessions", tag = "inventory", request_body = SessionInput,
    security(("session" = [])),
    responses((status = 201, body = Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(s): Valid<SessionInput>,
) -> laravel::Result<Created<Saved>> {
    if s.location.trim().is_empty() {
        return Err(invalid("ubicazione").into());
    }
    current.authorize(InventoryPolicy::manage, ()).await?;
    let session = create!(InventorySession {
        location: s.location.trim(),
        note: s
            .note
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned),
        by_account_id: current.id,
    })
    .await?;
    Ok(Created(Saved { id: session.id }))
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

async fn detail_of(id: Uuid) -> Result<StocktakeDetail, AppError> {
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

/// Il giro: attesi, letti e differenze. Permesso `person.read`.
#[utoipa::path(get, path = "/inventory-sessions/{inventory_session}", tag = "inventory", params(("inventory_session" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = StocktakeDetail), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<StocktakeDetail>> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let d = detail_of(id).await?;
    Ok(Json(d))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
#[utoipa::path(post, path = "/inventory-sessions/{inventory_session}/scan", tag = "inventory", params(("inventory_session" = Uuid, Path)),
    request_body = StocktakeScan, security(("session" = [])),
    responses((status = 200, body = StocktakeLine), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn scan(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(s): Valid<StocktakeScan>,
) -> laravel::Result<Json<StocktakeLine>> {
    let code = code_of(&s.code);
    if code.is_empty() {
        return Err(invalid("codice").into());
    }
    current.authorize(InventoryPolicy::manage, ()).await?;
    let location = InventorySession::query()
        .filter(InventorySession::id.eq(id) & InventorySession::closed_at.is_null())
        .value(InventorySession::location)
        .await?
        .ok_or_else(|| invalid("il giro è chiuso"))?;
    if let Some(c) = &s.condition
        && !in_list("asset_conditions", c).await?
    {
        return Err(invalid("condizione fuori dall'elenco").into());
    }
    let asset = Asset::first_where(Asset::code.eq(&code)).await?;
    let (asset_id, name, registered, condition, result) = match asset {
        Some(Asset {
            id: asset,
            name,
            location: at,
            condition,
            ..
        }) => {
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
    // leggerlo di nuovo aggiorna la riga: un upsert, anche con due letture insieme
    InventoryCheck::upsert(
        [row!(InventoryCheck {
            session_id: id,
            asset_id,
            code: &code,
            result,
            condition: s.condition.as_ref().or(condition.as_ref()).cloned(),
            at: laravel::now(),
        })],
        (
            InventoryCheck::tenant_id,
            InventoryCheck::session_id,
            InventoryCheck::code,
        ),
        (
            InventoryCheck::result,
            InventoryCheck::condition,
            InventoryCheck::at,
        ),
    )
    .await?;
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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CloseInput {
    /// Porta nell'ubicazione del giro (e alla condizione vista) i beni trovati qui ma
    /// registrati altrove.
    #[serde(default)]
    pub apply_changes: bool,
}

/// Chiude il giro: i beni attesi e non letti (e non in consegna) restano scritti come mancanti.
/// Permesso `inventory.manage`.
#[utoipa::path(post, path = "/inventory-sessions/{inventory_session}/close", tag = "inventory", params(("inventory_session" = Uuid, Path)),
    request_body = CloseInput, security(("session" = [])),
    responses((status = 200, body = StocktakeDetail), (status = 404, body = ErrorBody)))]
pub async fn close(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(c): Valid<CloseInput>,
) -> laravel::Result<Json<StocktakeDetail>> {
    current.authorize(InventoryPolicy::manage, ()).await?;
    // chiuso una volta sola: il giro aperto si blocca e poi si chiude
    let mut session = InventorySession::query()
        .filter(InventorySession::id.eq(id) & InventorySession::closed_at.is_null())
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    update!(session {
        closed_at: laravel::now(),
    })
    .await?;
    let location = session.location;
    // SQL: `insert … select` dei beni attesi e non letti
    crate::sql::query(
        "insert into inventory_check (session_id, asset_id, code, result)
         select $1, a.id, a.code, 'missing' from asset a
         where a.location = $2 and a.disposed_on is null
           and not exists (select 1 from inventory_check c where c.session_id = $1 and c.asset_id = a.id)
           and not exists (select 1 from asset_loan l where l.asset_id = a.id and l.returned_on is null)",
    )
    .bind(id)
    .bind(&location).exec()
    .await?;
    if c.apply_changes {
        // SQL: `update … from` dei beni cambiati, con la condizione vista
        crate::sql::query(
            "update asset a set location = $2, condition = coalesce(c.condition, a.condition)
             from inventory_check c where c.session_id = $1 and c.asset_id = a.id and c.result = 'changed'",
        )
        .bind(id)
        .bind(&location).exec()
        .await?;
    }
    let d = detail_of(id).await?;
    Ok(Json(d))
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ReportQuery {
    /// `pdf` (predefinito), `csv` o `xlsx`.
    #[param(inline, nullable)]
    pub format: Option<FileFormat>,
}

/// Il verbale del giro: ogni bene atteso o letto col suo esito. Permesso `person.read`.
#[utoipa::path(get, path = "/inventory-sessions/{inventory_session}/report", tag = "inventory", params(("inventory_session" = Uuid, Path), ReportQuery),
    security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream")))]
pub async fn report(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Query(q): Query<ReportQuery>,
) -> Result<Response, AppError> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let d = detail_of(id).await?;
    let locale = &current.tenant.default_locale;
    let conditions: std::collections::HashMap<String, String> =
        crate::actions::inventory::items_of("asset_conditions")
            .select(["i.code"])
            .add_select([
                db::raw!("coalesce(i.label_i18n ->> {locale}, i.label_i18n ->> 'it')")
                    .alias("label"),
            ])
            .get::<(String, String)>()
            .await?
            .into_iter()
            .collect();
    let operator: Option<String> = db::table("inventory_session as s")
        .join("account as a", col("a.id").eq(col("s.by_account_id")))
        .join("person as p", col("p.id").eq(col("a.person_id")))
        .select([db::raw!("p.first_name || ' ' || p.last_name").alias("name")])
        .filter(col("s.id").eq(id))
        .first()
        .await?;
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

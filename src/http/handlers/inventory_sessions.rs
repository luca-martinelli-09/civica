//! Inventario periodico (analisi M16): un giro per ubicazione (l'armadio A), i beni attesi lì,
//! la lettura dei QR col telefono e le differenze: trovato, mancante, cambiato (registrato
//! altrove o in un'altra condizione), non registrato. Alla chiusura i mancanti restano scritti e,
//! se si vuole, ubicazione e condizione dei cambiati si aggiornano. Il verbale si scarica.
//! Permesso `inventory.manage`.

use crate::http::Query;
use crate::http::Valid;
use axum::response::Response;
use laravel::http::{Created, Json};
use laravel::prelude::{Authorizable as _, Inject, Params};
use uuid::Uuid;

use laravel::db;
use laravel::model::{create, row, update};

use crate::AppState;
use crate::actions::inventory::{in_list, invalid};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{Asset, InventoryCheck, InventoryPolicy, InventorySession};
use crate::tabular::{Cell, FileFormat, Table};

use crate::actions::data::inventory_sessions::detail as detail_of;
pub use crate::actions::data::inventory_sessions::{Session, StocktakeDetail, StocktakeLine};

/// I giri di inventario, dal più recente. Permesso `person.read`.
#[utoipa::path(get, path = "/inventory-sessions", tag = "inventory", security(("session" = [])),
    responses((status = 200, body = Vec<Session>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Session>>> {
    current.authorize(InventoryPolicy::view_any, ()).await?;
    let rows = crate::actions::data::inventory_sessions::list().await?;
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
    crate::actions::data::inventory_sessions::mark_missing(id, &location).await?;
    if c.apply_changes {
        crate::actions::data::inventory_sessions::apply_changes(id, &location).await?;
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
    let operator = crate::actions::data::inventory_sessions::operator(id).await?;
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

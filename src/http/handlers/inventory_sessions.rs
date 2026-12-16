//! Inventario periodico (analisi M16): un giro per ubicazione (l'armadio A), i beni attesi lì,
//! la lettura dei QR col telefono e le differenze: trovato, mancante, cambiato (registrato
//! altrove o in un'altra condizione), non registrato. Alla chiusura i mancanti restano scritti e,
//! se si vuole, ubicazione e condizione dei cambiati si aggiornano. Il verbale si scarica.
//! Permesso `inventory.manage`.

use crate::actions::removals;
use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use laravel::model::{create, update as save};

use crate::actions::inventory::invalid;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::structure::Saved;
use crate::models::{InventoryPolicy, InventorySession};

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

/// Modifica un giro ancora aperto. Permesso `inventory.manage`.
#[utoipa::path(put, path = "/inventory-sessions/{inventory_session}", tag = "inventory", params(("inventory_session" = Uuid, Path)),
    request_body = SessionInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`inventory_session.in_use`")))]
pub async fn update(
    current: CurrentAccount,
    mut session: InventorySession,
    Valid(s): Valid<SessionInput>,
) -> laravel::Result<NoContent> {
    if s.location.trim().is_empty() {
        return Err(invalid("ubicazione").into());
    }
    current.authorize(InventoryPolicy::manage, ()).await?;
    removals::refuse_if(session.closed_at.is_some(), "inventory_session.in_use")?;
    save!(session {
        location: s.location.trim(),
        note: s
            .note
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned),
    })
    .await?;
    Ok(NoContent)
}

/// Elimina un giro ancora aperto, con le sue letture; uno chiuso è un verbale e resta. Permesso
/// `inventory.manage`.
#[utoipa::path(delete, path = "/inventory-sessions/{inventory_session}", tag = "inventory", params(("inventory_session" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"), (status = 404, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`inventory_session.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    session: InventorySession,
) -> laravel::Result<NoContent> {
    current.authorize(InventoryPolicy::manage, ()).await?;
    removals::refuse_if(session.closed_at.is_some(), "inventory_session.in_use")?;
    session.delete().await?;
    Ok(NoContent)
}

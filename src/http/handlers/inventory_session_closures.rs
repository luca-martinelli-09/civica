//! La chiusura di un giro di inventario: i mancanti restano scritti, i cambiati si aggiornano.

use crate::http::Valid;
use laravel::http::Json;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{InventoryPolicy, InventorySession};

use crate::actions::data::inventory_sessions::StocktakeDetail;
use crate::actions::data::inventory_sessions::detail as detail_of;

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
#[utoipa::path(post, path = "/inventory-sessions/{inventory_session}/closure", tag = "inventory", params(("inventory_session" = Uuid, Path)),
    request_body = CloseInput, security(("session" = [])),
    responses((status = 200, body = StocktakeDetail), (status = 404, body = ErrorBody)))]
pub async fn store(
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

//! I canali di contatto in uso (le voci attive).

use laravel::http::Json;

use crate::actions::data::contact_logs::Channel;
use crate::auth::CurrentAccount;

/// Canali di contatto in uso (le voci attive). È configurazione, non dati personali: basta un
/// account (chi è assegnato a una cosa da fare registra il contatto anche senza `person.read`).
#[utoipa::path(get, path = "/contact-channels", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<Channel>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Channel>>> {
    let locale = &current.tenant.default_locale;
    let rows = crate::actions::data::contact_logs::channels(locale).await?;
    Ok(Json(rows))
}

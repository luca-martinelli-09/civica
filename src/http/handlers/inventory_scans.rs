//! Le letture di un giro di inventario: un bene letto col QR è trovato, cambiato o non registrato.

use crate::http::Valid;
use laravel::http::Json;
use laravel::model::row;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::inventory::{in_list, invalid};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{Asset, InventoryCheck, InventoryPolicy, InventorySession};

use crate::actions::data::inventory_sessions::StocktakeLine;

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
#[utoipa::path(post, path = "/inventory-sessions/{inventory_session}/scans", tag = "inventory", params(("inventory_session" = Uuid, Path)),
    request_body = StocktakeScan, security(("session" = [])),
    responses((status = 200, body = StocktakeLine), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn store(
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

//! Le altre sessioni aperte dell'operatore della console, da chiudere tutte tranne questa.

use laravel::http::NoContent;
use serde_json::json;

use crate::actions::console::record;
use crate::auth::Operator;
use crate::error::ErrorBody;

/// Chiude tutte le altre sessioni dell'operatore.
#[utoipa::path(delete, path = "/platform/profile/sessions", tag = "platform",
    responses((status = 204), (status = 401, body = ErrorBody)))]
pub async fn destroy(operator: Operator) -> laravel::Result<NoContent> {
    let closed = crate::actions::data::platform_profile::close_other_sessions(
        operator.id,
        operator.session_id,
    )
    .await?;
    record(
        &operator,
        "session.revoke_others",
        None,
        json!({ "sessions_closed": closed }),
    )
    .await?;
    Ok(NoContent)
}

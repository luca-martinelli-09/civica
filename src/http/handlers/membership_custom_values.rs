//! I campi personalizzati di un socio (gruppi con `entity = membership`).

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::Authorizable as _;
use serde_json::{Map, Value};

use crate::actions::custom_fields;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{Membership, MembershipPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct MembershipCustomInput {
    /// Solo i campi da cambiare; `null` toglie il valore.
    pub values: Map<String, Value>,
}

/// Cambia i campi personalizzati di un socio. Permesso `membership.admit`, e i campi che l'account
/// può leggere.
#[utoipa::path(put, path = "/memberships/{membership}/custom", tag = "members", params(("membership" = Uuid, Path)),
    request_body = MembershipCustomInput, security(("session" = [])),
    responses((status = 204, description = "Salvati"),
              (status = 400, body = ErrorBody, description = "`custom.value_invalid`"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`: campo che l'account non legge"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut membership: Membership,
    Valid(c): Valid<MembershipCustomInput>,
) -> laravel::Result<NoContent> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    let mut custom = match &membership.custom {
        Value::Object(m) => m.clone(),
        _ => Map::new(),
    };
    for (key, value) in custom_fields::checked(&current, ENTITY, &c.values).await? {
        if value.is_null() {
            custom.remove(&key);
        } else {
            custom.insert(key, value);
        }
    }
    update!(membership {
        custom: Value::Object(custom)
    })
    .await?;
    Ok(NoContent)
}

pub(crate) const ENTITY: &str = "membership";

//! Il nome di un gruppo di campi personalizzati.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::model::update as save;
use laravel::prelude::{Authorizable as _, Params};
use serde_json::Value;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{self, CustomFieldGroupPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct GroupNameInput {
    /// Nella lingua dell'ente; le altre traduzioni restano.
    #[validate(required.message("structure.name_required"))]
    pub name: String,
}

/// Cambia il nome di un gruppo di campi. Permesso `structure.manage`.
#[utoipa::path(put, path = "/custom-field-groups/{group}/name", tag = "structure", params(("group" = Uuid, Path)),
    request_body = GroupNameInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`structure.name_required`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(input): Valid<GroupNameInput>,
) -> laravel::Result<NoContent> {
    current
        .authorize(CustomFieldGroupPolicy::update, ())
        .await?;
    let mut group = models::CustomFieldGroup::find_or_fail(id).await?;
    let mut name_i18n = group.name_i18n.clone();
    if let Value::Object(names) = &mut name_i18n {
        names.insert(
            current.tenant.default_locale.clone(),
            input.name.trim().into(),
        );
    }
    save!(group { name_i18n }).await?;
    Ok(NoContent)
}

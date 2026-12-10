//! Gruppi di campi personalizzati delle persone, dei rapporti o dei beni.

use crate::http::Valid;
use laravel::db::{self, col};
use laravel::http::Created;
use laravel::model::create;
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::custom_fields::{db_error, i18n, valid_code};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::custom_fields::FieldSaved;
use crate::models::{self, CustomFieldGroupPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct FieldGroupInput {
    pub code: String,
    #[validate(required.message("structure.name_required"))]
    pub name: String,
    /// `person` (predefinito), `organization`, `relationship` o `asset`.
    #[serde(default = "person")]
    pub entity: String,
    /// Solo per i beni: il codice della categoria a cui vale il gruppo; assente = tutte.
    pub asset_category: Option<String>,
}

fn person() -> String {
    "person".into()
}

/// Nuovo gruppo di campi delle persone (es. "Scheda sanitaria"). Permesso `structure.manage`.
#[utoipa::path(post, path = "/custom-field-groups", tag = "structure", request_body = FieldGroupInput,
    security(("session" = [])),
    responses((status = 201, body = FieldSaved), (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(input): Valid<FieldGroupInput>,
) -> laravel::Result<Created<FieldSaved>> {
    let code = valid_code(&input.code)?;
    let name = input.name.trim();
    let category = input.asset_category.as_deref().filter(|c| !c.is_empty());
    if !["person", "organization", "relationship", "asset"].contains(&input.entity.as_str())
        || (category.is_some() && input.entity != "asset")
    {
        return Err(AppError::CustomValueInvalid.into());
    }
    current
        .authorize(CustomFieldGroupPolicy::create, ())
        .await?;
    let category: Option<Uuid> = match category {
        Some(c) => Some(
            db::table("asset_category")
                .filter(col("code").eq(c))
                .value("id")
                .await?
                .ok_or(AppError::NotFound)?,
        ),
        None => None,
    };
    let id = create!(models::CustomFieldGroup {
        code,
        name_i18n: i18n(&current.tenant.default_locale, name),
        entity: input.entity,
        asset_category_id: category,
    })
    .await
    .map_err(db_error)?
    .id;
    Ok(Created(FieldSaved { id }))
}

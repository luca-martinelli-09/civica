//! Gruppi di campi personalizzati delle persone, delle organizzazioni, dei rapporti o dei beni.

use crate::http::Valid;
use laravel::http::{Created, NoContent};
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::actions::custom_fields::{db_error, i18n, valid_code};
use crate::actions::removals;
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
    /// `person` (predefinito), `organization`, `party` (persone e organizzazioni), `relationship`,
    /// `asset` o `membership` (i soci).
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
    if ![
        "person",
        "organization",
        "party",
        "relationship",
        "asset",
        "membership",
    ]
    .contains(&input.entity.as_str())
        || (category.is_some() && input.entity != "asset")
    {
        return Err(AppError::CustomValueInvalid.into());
    }
    current
        .authorize(CustomFieldGroupPolicy::create, ())
        .await?;
    let category: Option<Uuid> = match category {
        Some(c) => Some(
            crate::actions::data::custom_field_groups::asset_category_id(c)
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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AppliesToInput {
    /// `person`, `organization` o `party` (entrambe).
    pub entity: String,
}

/// A chi vale un gruppo dell'anagrafica: persone, organizzazioni o entrambe. I dati particolari
/// stanno solo sulle persone: un gruppo che ne ha resta delle persone. Permesso `structure.manage`.
#[utoipa::path(put, path = "/custom-field-groups/{group}/applies-to", tag = "structure",
    params(("group" = Uuid, Path)), request_body = AppliesToInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`custom.value_invalid`: entità non ammessa o gruppo con dati particolari"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params(group): Params<Uuid>,
    Valid(input): Valid<AppliesToInput>,
) -> laravel::Result<NoContent> {
    if !["person", "organization", "party"].contains(&input.entity.as_str()) {
        return Err(AppError::CustomValueInvalid.into());
    }
    current
        .authorize(CustomFieldGroupPolicy::update, ())
        .await?;
    let now = crate::actions::data::custom_field_groups::entity(group).await?;
    match now.as_deref() {
        None => return Err(AppError::NotFound.into()),
        Some("person" | "organization" | "party") => {}
        Some(_) => return Err(AppError::CustomValueInvalid.into()),
    }
    let special = crate::actions::data::custom_field_groups::has_special(group).await?;
    if special && input.entity != "person" {
        return Err(AppError::CustomValueInvalid.into());
    }
    crate::actions::data::custom_field_groups::set_entity(group, &input.entity).await?;
    Ok(NoContent)
}

/// Elimina un gruppo senza campi. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/custom-field-groups/{group}", tag = "structure", params(("group" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`custom_field_group.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current
        .authorize(CustomFieldGroupPolicy::update, ())
        .await?;
    removals::refuse_if_linked(
        "custom_field_def",
        "group_id",
        id,
        "custom_field_group.in_use",
    )
    .await?;
    removals::remove("custom_field_group", id, "custom_field_group.in_use").await?;
    Ok(NoContent)
}

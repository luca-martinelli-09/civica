//! Unità organizzative dell'ente: sezioni, scuole, gruppi.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update as save};
use laravel::prelude::{Authorizable as _, Params};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::events;
use crate::http::handlers::structure::{Saved, db_error, required, valid_code};
use crate::models::{self, SectionPolicy};

pub use crate::actions::data::units::{Unit, sections};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct UnitInput {
    pub code: String,
    /// Nella lingua dell'ente; le altre traduzioni restano.
    #[validate(required.message("structure.name_required"))]
    pub name: String,
    pub legal_entity_id: Uuid,
    pub unit_type_id: Option<Uuid>,
    pub active: bool,
}

/// Nuova unità organizzativa (sezione, scuola, gruppo). Permesso `structure.manage`.
/// Unità attive dell'ente, per scegliere dove sta un'offerta o un gruppo. Permesso `person.read`.
#[utoipa::path(get, path = "/units", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<Unit>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Unit>>> {
    current.authorize(SectionPolicy::view_any, ()).await?;
    let rows = sections(&current.tenant.default_locale, true).await?;
    Ok(Json(rows))
}

#[utoipa::path(post, path = "/units", tag = "structure", request_body = UnitInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`"),
              (status = 404, body = ErrorBody, description = "`not_found`: entità o tipo inesistenti"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(input): Valid<UnitInput>,
) -> laravel::Result<Created<Saved>> {
    let (code, name) = (valid_code(&input.code)?, required(&input.name)?);
    current.authorize(SectionPolicy::manage, ()).await?;
    let id = create!(models::Section {
        code,
        name_i18n: json!({ current.tenant.default_locale.as_str(): name }),
        legal_entity_id: input.legal_entity_id,
        unit_type_id: input.unit_type_id,
        active: input.active,
    })
    .await
    .map_err(db_error)?
    .id;
    events::emit("unit.created", "section", id, json!({})).await?;
    Ok(Created(Saved { id }))
}

/// Modifica di un'unità (anche disattivarla). Permesso `structure.manage`.
#[utoipa::path(put, path = "/units/{unit}", tag = "structure", params(("unit" = Uuid, Path)),
    request_body = UnitInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(input): Valid<UnitInput>,
) -> laravel::Result<NoContent> {
    let (code, name) = (valid_code(&input.code)?, required(&input.name)?);
    current.authorize(SectionPolicy::manage, ()).await?;
    let mut unit = models::Section::find_or_fail(id).await?;
    let mut name_i18n = unit.name_i18n.clone();
    if let Value::Object(names) = &mut name_i18n {
        names.insert(current.tenant.default_locale.clone(), name.into());
    }
    save!(unit {
        code,
        name_i18n,
        legal_entity_id: input.legal_entity_id,
        unit_type_id: input.unit_type_id,
        active: input.active,
    })
    .await
    .map_err(db_error)?;
    events::emit("unit.updated", "section", id, json!({})).await?;
    Ok(NoContent)
}

/// Elimina un'unità senza attività, spazi, beni né persone. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/units/{unit}", tag = "structure", params(("unit" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`unit.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(SectionPolicy::manage, ()).await?;
    removals::remove("section", id, "unit.in_use").await?;
    Ok(NoContent)
}

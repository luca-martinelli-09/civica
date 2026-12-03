//! Unità organizzative dell'ente: sezioni, scuole, gruppi.

use crate::http::Valid;
use laravel::db::{self, col};
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update as save};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::http::handlers::structure::{Saved, db_error, required, valid_code};
use crate::models::{self, SectionPolicy};

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct Unit {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub legal_entity_id: Uuid,
    pub unit_type_id: Option<Uuid>,
    pub active: bool,
}

/// Le unità (tutte o solo le attive), per nome nella lingua dell'ente.
pub(crate) async fn sections(locale: &str, only_active: bool) -> Result<Vec<Unit>, AppError> {
    Ok(db::table("section")
        .select(["id", "code"])
        .add_select([models::name_in(locale).alias("name")])
        .add_select(["legal_entity_id", "unit_type_id", "active"])
        .when(only_active, |q| q.filter(col("active").eq(true)))
        .order_by(db::raw!("not active"))
        .order_by("name")
        .get()
        .await?)
}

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

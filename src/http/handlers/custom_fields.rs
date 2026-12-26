//! Campi personalizzati (analisi §17.6): l'ente aggiunge "Sa nuotare" o la scheda sanitaria senza
//! sviluppo. Le classi di riservatezza sono in `actions::custom_fields`.

use crate::actions::removals;
use crate::http::Query;
use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::custom_fields::{FieldDef, FieldType, PrivacyClass, db_error, defs_of};
use crate::actions::data::custom_fields::FieldInput;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, CustomFieldGroupPolicy};
use crate::permissions::STRUCTURE_MANAGE;

#[derive(Serialize, utoipa::ToSchema)]
pub struct FieldSaved {
    pub id: Uuid,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct FieldGroup {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    /// A chi vale: `person`, `organization`, `party` (entrambi), `relationship`, `asset` o `membership` (i soci).
    pub entity: String,
    /// Solo per i beni: il codice della categoria a cui vale il gruppo; assente = tutte.
    pub asset_category: Option<String>,
    pub fields: Vec<FieldDef>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EntityQuery {
    /// `person` (predefinito), `organization`, `relationship`, `asset` o `membership`; con `person` e
    /// `organization` anche i gruppi che valgono per entrambi; `party` = tutti quelli
    /// dell'anagrafica.
    #[param(nullable)]
    pub entity: Option<String>,
}

/// Gruppi e campi personalizzati delle persone, dei rapporti, dei beni o dei soci (definizioni, senza
/// valori). Permesso `person.read`.
#[utoipa::path(get, path = "/custom-fields", tag = "structure", params(EntityQuery), security(("session" = [])),
    responses((status = 200, body = Vec<FieldGroup>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<EntityQuery>,
) -> laravel::Result<Json<Vec<FieldGroup>>> {
    let entity = q.entity.unwrap_or_else(|| "person".into());
    current
        .authorize(CustomFieldGroupPolicy::view_any, ())
        .await?;
    let locale = &current.tenant.default_locale;
    let groups = crate::actions::data::custom_fields::groups(locale, &entity).await?;
    let all = defs_of(locale, &entity).await?;
    Ok(Json(
        groups
            .into_iter()
            .map(|(id, code, entity, name, asset_category)| FieldGroup {
                fields: all.iter().filter(|f| f.group_id == id).cloned().collect(),
                id,
                code,
                name,
                entity,
                asset_category,
            })
            .collect(),
    ))
}

fn check_field(f: &FieldInput) -> Result<(String, String), AppError> {
    let key = f.key.trim().to_lowercase();
    let key_ok = key.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    if !key_ok {
        return Err(AppError::CodeInvalid);
    }
    let label = f.label.trim();
    let needs_list = matches!(f.field_type, FieldType::Choice | FieldType::MultiChoice);
    if needs_list != f.option_list_id.is_some() {
        return Err(AppError::FieldListMismatch);
    }
    Ok((key, label.to_owned()))
}

/// I dati particolari (cifrati) stanno solo sulle persone.
async fn special_only_on_people(group: Uuid, class: PrivacyClass) -> Result<(), AppError> {
    let entity = models::CustomFieldGroup::query()
        .filter(models::CustomFieldGroup::id.eq(group))
        .value(models::CustomFieldGroup::entity)
        .await?;
    if class == PrivacyClass::Special && entity.as_deref() != Some("person") {
        return Err(AppError::CustomValueInvalid);
    }
    Ok(())
}

/// Nuovo campo personalizzato. Permesso `structure.manage`.
#[utoipa::path(post, path = "/custom-fields", tag = "structure", request_body = FieldInput,
    security(("session" = [])),
    responses((status = 201, body = FieldSaved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`, `custom.list_mismatch`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`: chiave già usata")))]
pub async fn store(
    current: CurrentAccount,
    Valid(f): Valid<FieldInput>,
) -> laravel::Result<Created<FieldSaved>> {
    let (key, label) = check_field(&f)?;
    current.require(STRUCTURE_MANAGE).await?;
    special_only_on_people(f.group_id, f.privacy_class).await?;
    let locale = &current.tenant.default_locale;
    let help = f.help.as_deref().map(str::trim).filter(|h| !h.is_empty());
    let id = crate::actions::data::custom_fields::insert(&f, key, locale, label, help)
        .await
        .map_err(db_error)?;
    Ok(Created(FieldSaved { id }))
}

/// Modifica un campo (la chiave e il tipo restano: i valori già salvati non cambiano forma).
/// Permesso `structure.manage`.
#[utoipa::path(put, path = "/custom-fields/{custom_field}", tag = "structure", params(("custom_field" = Uuid, Path)),
    request_body = FieldInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(f): Valid<FieldInput>,
) -> laravel::Result<NoContent> {
    let (_, label) = check_field(&f)?;
    current.require(STRUCTURE_MANAGE).await?;
    let group: Uuid = crate::actions::data::custom_fields::group_of(id)
        .await?
        .ok_or(AppError::NotFound)?;
    special_only_on_people(group, f.privacy_class).await?;
    // aprire a più persone i valori già scritti vale quanto dare un ruolo
    let (class, roles) = crate::actions::data::custom_fields::privacy_of(id)
        .await?
        .ok_or(AppError::NotFound)?;
    if f.privacy_class < class
        || class > PrivacyClass::Common && f.read_roles.iter().any(|r| !roles.contains(r))
    {
        current.require(crate::permissions::ROLE_MANAGE).await?;
        if class == PrivacyClass::Special {
            current
                .require(crate::permissions::HEALTH_DATA_READ)
                .await?;
        }
    }
    if f.privacy_class == PrivacyClass::Special && class != PrivacyClass::Special {
        // i valori già scritti resterebbero in chiaro, fuori dalla cifratura dei dati sanitari
        let (key, entity, _) = crate::actions::data::custom_fields::identity(id)
            .await?
            .ok_or(AppError::NotFound)?;
        removals::refuse_if(
            crate::actions::data::custom_fields::has_values(&key, &entity, false).await?,
            "custom_field.in_use",
        )?;
    }
    let locale = &current.tenant.default_locale;
    let help = f.help.as_deref().map(str::trim).filter(|h| !h.is_empty());
    let updated = crate::actions::data::custom_fields::update(id, &f, locale, label, help)
        .await
        .map_err(db_error)?;
    if updated == 0 {
        Err(AppError::NotFound.into())
    } else {
        Ok(NoContent)
    }
}

/// Elimina un campo che nessuno ha compilato e nessuna regola usa. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/custom-fields/{custom_field}", tag = "structure", params(("custom_field" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`custom_field.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.require(STRUCTURE_MANAGE).await?;
    let (key, entity, special) = crate::actions::data::custom_fields::identity(id)
        .await?
        .ok_or(AppError::NotFound)?;
    let used = crate::actions::data::custom_fields::has_values(&key, &entity, special).await?
        || removals::named_in_conditions(&format!("custom.{key}"), None).await?;
    removals::refuse_if(used, "custom_field.in_use")?;
    removals::remove("custom_field_def", id, "custom_field.in_use").await?;
    Ok(NoContent)
}

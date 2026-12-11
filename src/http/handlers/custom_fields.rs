//! Campi personalizzati (analisi §17.6): l'ente aggiunge "Sa nuotare" o la scheda sanitaria senza
//! sviluppo. Le classi di riservatezza sono in `actions::custom_fields`.

use crate::http::Query;
use crate::http::Valid;
use laravel::db::{self, col};
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::custom_fields::{FieldDef, FieldType, PrivacyClass, db_error, defs_of, scope};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, CustomFieldGroupPolicy};
use crate::permissions::STRUCTURE_MANAGE;
use crate::sql::Fetch as _;

#[derive(Serialize, utoipa::ToSchema)]
pub struct FieldSaved {
    pub id: Uuid,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct FieldGroup {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    /// A chi vale: `person`, `organization`, `party` (entrambi), `relationship` o `asset`.
    pub entity: String,
    /// Solo per i beni: il codice della categoria a cui vale il gruppo; assente = tutte.
    pub asset_category: Option<String>,
    pub fields: Vec<FieldDef>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EntityQuery {
    /// `person` (predefinito), `organization`, `relationship` o `asset`; con `person` e
    /// `organization` anche i gruppi che valgono per entrambi; `party` = tutti quelli
    /// dell'anagrafica.
    #[param(nullable)]
    pub entity: Option<String>,
}

/// Gruppi e campi personalizzati delle persone, dei rapporti o dei beni (definizioni, senza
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
    let category = db::table("asset_category as c")
        .select(["c.code"])
        .filter(col("c.id").eq(col("custom_field_group.asset_category_id")));
    let groups: Vec<(Uuid, String, String, String, Option<String>)> =
        db::table("custom_field_group")
            .select(["id", "code", "entity"])
            .add_select([models::name_in(locale).alias("name")])
            .add_select([category.alias("asset_category")])
            .filter(col("entity").is_in(scope(&entity)) & col("active").eq(true))
            .order_by("sort")
            .order_by("name")
            .get()
            .await?;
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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct FieldInput {
    pub group_id: Uuid,
    /// Chiave stabile nei valori; non si cambia dopo la creazione.
    pub key: String,
    #[validate(required.message("structure.name_required"))]
    pub label: String,
    pub help: Option<String>,
    #[serde(rename = "type")]
    pub field_type: FieldType,
    pub option_list_id: Option<Uuid>,
    #[serde(default)]
    pub required: bool,
    pub privacy_class: PrivacyClass,
    #[serde(default)]
    pub read_roles: Vec<String>,
    #[serde(default = "crate::support::yes")]
    pub active: bool,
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
    // SQL: l'ordine è il successivo del gruppo
    let id = crate::sql::query(
        "insert into custom_field_def (group_id, key, label_i18n, help_i18n, type, option_list_id, required,
                                       privacy_class, read_roles, active,
                                       sort)
         values ($1, $2, jsonb_build_object($3::text, $4::text),
                 case when $5::text is null then null else jsonb_build_object($3::text, $5::text) end,
                 $6, $7, $8, $9, $10, $11,
                 (select coalesce(max(sort), 0) + 1 from custom_field_def where group_id = $1))
         returning id",
    )
    .bind(f.group_id)
    .bind(key)
    .bind(locale)
    .bind(label)
    .bind(help)
    .bind(f.field_type)
    .bind(f.option_list_id)
    .bind(f.required)
    .bind(f.privacy_class)
    .bind(serde_json::json!(f.read_roles))
    .bind(f.active).scalar_one()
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
    let group: Uuid = db::table("custom_field_def")
        .filter(col("id").eq(id))
        .value("group_id")
        .await?
        .ok_or(AppError::NotFound)?;
    special_only_on_people(group, f.privacy_class).await?;
    let locale = &current.tenant.default_locale;
    let help = f.help.as_deref().map(str::trim).filter(|h| !h.is_empty());
    // SQL: etichetta e aiuto si fondono nei jsonb
    let updated = crate::sql::query(
        "update custom_field_def set label_i18n = label_i18n || jsonb_build_object($2::text, $3::text),
                help_i18n = case when $4::text is null then help_i18n - $2
                                 else coalesce(help_i18n, '{}') || jsonb_build_object($2::text, $4::text) end,
                required = $5, privacy_class = $6, read_roles = $7, active = $8, option_list_id = coalesce($9, option_list_id)
         where id = $1",
    )
    .bind(id)
    .bind(locale)
    .bind(label)
    .bind(help)
    .bind(f.required)
    .bind(f.privacy_class)
    .bind(serde_json::json!(f.read_roles))
    .bind(f.active)
    .bind(f.option_list_id).exec()
    .await
    .map_err(db_error)?
    ;
    if updated == 0 {
        Err(AppError::NotFound.into())
    } else {
        Ok(NoContent)
    }
}

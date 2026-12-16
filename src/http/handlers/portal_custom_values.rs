//! I campi personalizzati nell'area riservata: la famiglia vede i campi che l'ente ha messo in
//! `read` o `edit` e cambia solo quelli in `edit`, per sé e per i figli che può iscrivere. I dati
//! particolari si decifrano e ogni loro lettura resta nell'audit, come nel gestionale.

use std::collections::HashMap;

use laravel::http::{Json, NoContent};
use laravel::prelude::{Inject, Params};
use serde::Serialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::actions::custom_fields::{
    FieldDef, FieldType, PortalAccess, PrivacyClass, check_value, defs, list_items, special_values,
    write,
};
use crate::actions::portal::{editable, visible};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::http::handlers::option_lists::OptionItem;
use crate::http::handlers::person_custom_values::CustomUpdate;
use crate::models;

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalField {
    pub id: Uuid,
    pub key: String,
    pub label: String,
    pub help: Option<String>,
    #[serde(rename = "type")]
    pub field_type: FieldType,
    pub option_list_id: Option<Uuid>,
    pub required: bool,
    /// Le voci attive dei campi a scelta, in ordine.
    pub options: Vec<OptionItem>,
    /// Chi accede lo può cambiare: campo `edit` e persona di cui cambia i dati.
    pub editable: bool,
}

impl PortalField {
    /// Il campo con le sue voci ([`options`]), da compilare.
    pub(crate) fn new(f: &FieldDef, options: &HashMap<Uuid, Vec<OptionItem>>) -> Self {
        Self {
            id: f.id,
            key: f.key.clone(),
            label: f.label.clone(),
            help: f.help.clone(),
            field_type: f.field_type,
            option_list_id: f.option_list_id,
            required: f.required,
            options: f
                .option_list_id
                .and_then(|l| options.get(&l).cloned())
                .unwrap_or_default(),
            editable: true,
        }
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalFieldGroup {
    pub id: Uuid,
    pub name: String,
    pub fields: Vec<PortalField>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalCustom {
    /// I gruppi con almeno un campo visibile alla famiglia.
    pub groups: Vec<PortalFieldGroup>,
    /// I valori di quei campi, per chiave.
    #[schema(value_type = Object)]
    pub values: Map<String, Value>,
}

/// I campi attivi delle persone che la famiglia vede.
async fn portal_defs(locale: &str) -> Result<Vec<FieldDef>, AppError> {
    Ok(defs(locale)
        .await?
        .into_iter()
        .filter(|f| f.active && f.portal != PortalAccess::Hidden)
        .collect())
}

/// Le voci attive degli elenchi, in ordine, con l'etichetta nella lingua dell'ente.
pub(crate) async fn options(locale: &str) -> Result<HashMap<Uuid, Vec<OptionItem>>, AppError> {
    let items = models::OptionItem::query()
        .filter(models::OptionItem::active.eq(true))
        .order_by(models::OptionItem::sort)
        .order_by(models::OptionItem::code)
        .get()
        .await?;
    Ok(items.into_iter().fold(HashMap::new(), |mut acc, i| {
        acc.entry(i.option_list_id).or_default().push(OptionItem {
            label: models::localized(&i.label_i18n, locale).unwrap_or_else(|| i.code.clone()),
            code: i.code,
            active: true,
        });
        acc
    }))
}

/// I campi personalizzati che la famiglia vede di una sua persona, raggruppati, con i valori.
/// Basta l'accesso; la lettura di dati particolari resta nell'audit.
#[utoipa::path(get, path = "/portal/people/{person}/custom", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = PortalCustom), (status = 404, body = ErrorBody)))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<PortalCustom>> {
    let person = visible(current.person_id, id).await?;
    let can_edit = person.relation != "ward" || person.can_enroll;
    let locale = &current.tenant.default_locale;
    let fields = portal_defs(locale).await?;
    let p = models::Person::find_or_fail(id).await?;
    let common = p.custom.as_object().cloned().unwrap_or_default();
    let special = if fields
        .iter()
        .any(|f| f.privacy_class == PrivacyClass::Special)
    {
        special_values(&state, current.tenant.id, &p).await?
    } else {
        Map::new()
    };
    let mut values = Map::new();
    let mut read_special = Vec::new();
    for f in &fields {
        let source = if f.privacy_class == PrivacyClass::Special {
            &special
        } else {
            &common
        };
        if let Some(v) = source.get(&f.key) {
            values.insert(f.key.clone(), v.clone());
            if f.privacy_class == PrivacyClass::Special {
                read_special.push(f.key.as_str());
            }
        }
    }
    if !read_special.is_empty() {
        crate::actions::data::person_custom_values::log_read(
            current.id,
            id,
            json!({ "special_fields": read_special, "portal": true }),
        )
        .await?;
    }
    let options = options(locale).await?;
    let groups = crate::actions::data::custom_fields::groups(locale, "person")
        .await?
        .into_iter()
        .map(|(group_id, _, _, name, _)| PortalFieldGroup {
            id: group_id,
            name,
            fields: fields
                .iter()
                .filter(|f| f.group_id == group_id)
                .map(|f| PortalField {
                    editable: can_edit && f.portal == PortalAccess::Edit,
                    ..PortalField::new(f, &options)
                })
                .collect(),
        })
        .filter(|g| !g.fields.is_empty())
        .collect();
    Ok(Json(PortalCustom { groups, values }))
}

/// Cambia i campi personalizzati in `edit` di sé o di un figlio che si può iscrivere; solo i
/// campi da cambiare, `null` toglie il valore.
#[utoipa::path(put, path = "/portal/people/{person}/custom", tag = "portal", params(("person" = Uuid, Path)),
    request_body = CustomUpdate, security(("session" = [])),
    responses((status = 204, description = "Salvati"),
              (status = 400, body = ErrorBody, description = "`custom.value_invalid`"),
              (status = 403, body = ErrorBody, description = "`portal.not_editable`; `auth.forbidden`: campo che la famiglia non cambia"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(update): Valid<CustomUpdate>,
) -> laravel::Result<NoContent> {
    editable(current.person_id, id).await?;
    let fields = portal_defs(&current.tenant.default_locale).await?;
    let items = list_items().await?;
    let mut common = Map::new();
    let mut special = Map::new();
    for (key, value) in update.values {
        let f = fields
            .iter()
            .find(|f| f.key == key && f.portal == PortalAccess::Edit)
            .ok_or(AppError::Forbidden("custom.field"))?;
        if !check_value(f, &value, &items) {
            return Err(AppError::CustomValueInvalid.into());
        }
        let target = if f.privacy_class == PrivacyClass::Special {
            &mut special
        } else {
            &mut common
        };
        target.insert(key, value);
    }
    write(&state, current.tenant.id, id, common, special).await?;
    Ok(NoContent)
}

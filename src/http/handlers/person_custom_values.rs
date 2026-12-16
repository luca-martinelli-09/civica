//! Valori dei campi personalizzati di una persona: si leggono e scrivono solo i campi che l'account
//! può leggere; i dati particolari sono cifrati e ogni loro lettura resta nell'audit.

use std::collections::HashSet;

use crate::http::Valid;
use laravel::db::{self, values};
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::actions::custom_fields::{
    PrivacyClass, SPECIAL_CONTEXT, check_value, defs, list_items, readable,
};
use crate::auth::CurrentAccount;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, Person};
use crate::permissions::PERSON_WRITE;

#[derive(Serialize, utoipa::ToSchema)]
pub struct CustomValues {
    /// Valori dei campi leggibili, per chiave.
    #[schema(value_type = Object)]
    pub values: Map<String, Value>,
    /// Chiavi dei campi che l'account non può vedere: l'interfaccia mostra "riservato".
    pub hidden: Vec<String>,
}

/// I dati particolari della persona, decifrati.
pub(crate) async fn special_values(
    state: &AppState,
    tenant: Uuid,
    person: &Person,
) -> Result<Map<String, Value>, AppError> {
    match &person.custom_special_enc {
        None => Ok(Map::new()),
        Some(enc) => {
            let plain = crypto::decrypt(&state.master_key, tenant, SPECIAL_CONTEXT, enc).await?;
            serde_json::from_slice(&plain).map_err(|e| AppError::Internal(e.to_string()))
        }
    }
}

/// Valori dei campi personalizzati di una persona. La lettura di dati particolari resta
/// nell'audit. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/custom", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = CustomValues), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    person: Person,
) -> laravel::Result<Json<CustomValues>> {
    current
        .authorize(models::PersonPolicy::view_any, ())
        .await?;
    let all = defs(&current.tenant.default_locale).await?;
    let all_keys: Vec<String> = all.iter().map(|f| f.key.clone()).collect();
    let visible = readable(current.id, all).await?;
    let common: Map<String, Value> = person.custom.as_object().cloned().unwrap_or_default();
    let special_keys: Vec<&str> = visible
        .iter()
        .filter(|f| f.privacy_class == PrivacyClass::Special)
        .map(|f| f.key.as_str())
        .collect();
    let special = if special_keys.is_empty() {
        Map::new()
    } else {
        special_values(&state, current.tenant.id, &person).await?
    };
    let mut values = Map::new();
    for f in &visible {
        let source = if f.privacy_class == PrivacyClass::Special {
            &special
        } else {
            &common
        };
        if let Some(v) = source.get(&f.key) {
            values.insert(f.key.clone(), v.clone());
        }
    }
    let read_special: Vec<&&str> = special_keys
        .iter()
        .filter(|k| values.contains_key(**k))
        .collect();
    if !read_special.is_empty() {
        crate::actions::data::person_custom_values::log_read(
            current.id,
            person.id,
            json!({ "special_fields": read_special }),
        )
        .await?;
    }
    let visible_keys: HashSet<&str> = visible.iter().map(|f| f.key.as_str()).collect();
    Ok(Json(CustomValues {
        values,
        hidden: all_keys
            .into_iter()
            .filter(|k| !visible_keys.contains(k.as_str()))
            .collect(),
    }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CustomUpdate {
    /// Solo i campi da cambiare; `null` toglie il valore.
    #[schema(value_type = Object)]
    pub values: Map<String, Value>,
}

/// Salva valori dei campi personalizzati. Si scrivono solo i campi che l'account può leggere.
/// Permesso `person.write`.
#[utoipa::path(put, path = "/persons/{person}/custom", tag = "persons", params(("person" = Uuid, Path)),
    request_body = CustomUpdate, security(("session" = [])),
    responses((status = 204, description = "Salvati"),
              (status = 400, body = ErrorBody, description = "`custom.value_invalid`"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`: campo riservato")))]
pub async fn update(
    state: Inject<AppState>,
    current: CurrentAccount,
    Params(person): Params<Uuid>,
    Valid(update): Valid<CustomUpdate>,
) -> laravel::Result<NoContent> {
    current.require(PERSON_WRITE).await?;
    let all = defs(&current.tenant.default_locale).await?;
    let visible = readable(current.id, all).await?;
    let items = list_items().await?;
    let mut common = Map::new();
    let mut special = Map::new();
    for (key, value) in update.values {
        let f = visible
            .iter()
            .find(|f| f.key == key)
            .ok_or(AppError::Forbidden("custom.field"))?;
        if !f.active || !check_value(f, &value, &items) {
            return Err(AppError::CustomValueInvalid.into());
        }
        let target = if f.privacy_class == PrivacyClass::Special {
            &mut special
        } else {
            &mut common
        };
        target.insert(key, value);
    }
    write(&state, current.tenant.id, person, common, special).await?;
    Ok(NoContent)
}

/// Scrive valori già controllati: i comuni nel jsonb della persona (`null` toglie la chiave), i
/// particolari cifrati con la chiave dell'ente.
pub(crate) async fn write(
    state: &AppState,
    tenant: Uuid,
    person: Uuid,
    common: Map<String, Value>,
    special: Map<String, Value>,
) -> Result<(), AppError> {
    if !common.is_empty() {
        // le chiavi con null si tolgono, le altre si sostituiscono
        let common = Value::Object(common);
        let updated = Person::query()
            .filter(Person::id.eq(person) & Person::deleted_at.is_null())
            .update_values(values! { custom: db::raw!("jsonb_strip_nulls(custom || {common})") })
            .await?;
        if updated == 0 {
            return Err(AppError::NotFound);
        }
    }
    if !special.is_empty() {
        let mut current_values =
            special_values(state, tenant, &Person::find_or_fail(person).await?).await?;
        for (k, v) in special {
            if v.is_null() {
                current_values.remove(&k);
            } else {
                current_values.insert(k, v);
            }
        }
        let plain =
            serde_json::to_vec(&current_values).map_err(|e| AppError::Internal(e.to_string()))?;
        let enc = crypto::encrypt(&state.master_key, tenant, SPECIAL_CONTEXT, &plain).await?;
        update!(Person::query().filter(Person::id.eq(person)) {
            custom_special_enc: enc,
        })
        .await?;
    }
    Ok(())
}

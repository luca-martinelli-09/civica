//! Elenchi di opzioni dei campi personalizzati (analisi §17.6), con le voci in ordine.

use std::collections::HashSet;

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{Relation as _, create, update};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::custom_fields::{db_error, i18n, valid_code};
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::custom_fields::FieldSaved;
use crate::models::{self, OptionListPolicy};

#[laravel::input]
#[derive(Clone, Serialize, utoipa::ToSchema)]
pub struct OptionItem {
    pub code: String,
    pub label: String,
    #[serde(default = "crate::support::yes")]
    pub active: bool,
}

/// Gli elenchi che il gestionale crea e legge per codice.
const SYSTEM_LISTS: [&str; 6] = [
    "asset_statuses",
    "asset_conditions",
    "loan_kinds",
    "office_roles",
    "staff_roles",
    "contact_channels",
];

#[derive(Serialize, utoipa::ToSchema)]
pub struct OptionList {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub items: Vec<OptionItem>,
}

/// Elenchi di opzioni dell'ente con le voci, in ordine. Permesso `person.read`.
#[utoipa::path(get, path = "/option-lists", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<OptionList>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<OptionList>>> {
    current.authorize(OptionListPolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    let lists = models::OptionList::query()
        .with(models::OptionList::items.query(|items| {
            items
                .order_by(models::OptionItem::sort)
                .order_by(models::OptionItem::code)
        }))
        .order_by(models::name_in(locale).asc())
        .get()
        .await?;
    let label = |texts: &Value| {
        [locale.as_str(), "it"]
            .into_iter()
            .find_map(|key| texts.get(key)?.as_str())
            .unwrap_or_default()
            .to_owned()
    };
    let rows = lists
        .into_iter()
        .map(|l| OptionList {
            id: l.id,
            name: models::localized(&l.name_i18n, locale).unwrap_or_default(),
            items: l
                .items
                .iter()
                .map(|i| OptionItem {
                    code: i.code.clone(),
                    label: label(&i.label_i18n),
                    active: i.active,
                })
                .collect(),
            code: l.code,
        })
        .collect();
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OptionListInput {
    pub code: String,
    #[validate(required.message("structure.name_required"))]
    pub name: String,
    /// Nell'ordine voluto. Le voci tolte si disattivano: lo storico resta leggibile.
    pub items: Vec<OptionItem>,
}

async fn save_items(list: Uuid, locale: &str, items: &[OptionItem]) -> Result<(), AppError> {
    let mut seen = HashSet::new();
    for (sort, item) in items.iter().enumerate() {
        let code = valid_code(&item.code)?;
        let label = item.label.trim();
        if label.is_empty() {
            return Err(AppError::NameRequired);
        }
        if !seen.insert(code.clone()) {
            return Err(AppError::CodeTaken);
        }
        crate::actions::data::option_lists::upsert_item(
            list,
            &code,
            locale,
            label,
            sort as i32,
            item.active,
        )
        .await?;
    }
    let codes: Vec<String> = seen.into_iter().collect();
    update!(models::OptionItem::query()
        .filter(models::OptionItem::option_list_id.eq(list))
        .filter(models::OptionItem::code.is_not_in(&codes)) {
        active: false,
    })
    .await?;
    Ok(())
}

/// Nuovo elenco di opzioni. Permesso `structure.manage`.
#[utoipa::path(post, path = "/option-lists", tag = "structure", request_body = OptionListInput,
    security(("session" = [])),
    responses((status = 201, body = FieldSaved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(input): Valid<OptionListInput>,
) -> laravel::Result<Created<FieldSaved>> {
    let code = valid_code(&input.code)?;
    let name = input.name.trim();
    current.authorize(OptionListPolicy::create, ()).await?;
    let locale = current.tenant.default_locale.clone();
    let id = create!(models::OptionList {
        code,
        name_i18n: i18n(&locale, name),
    })
    .await
    .map_err(db_error)?
    .id;
    save_items(id, &locale, &input.items).await?;
    Ok(Created(FieldSaved { id }))
}

/// Modifica nome e voci di un elenco. Permesso `structure.manage`.
#[utoipa::path(put, path = "/option-lists/{option_list}", tag = "structure", params(("option_list" = Uuid, Path)),
    request_body = OptionListInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut list: models::OptionList,
    Valid(input): Valid<OptionListInput>,
) -> laravel::Result<NoContent> {
    let name = input.name.trim();
    current.authorize(OptionListPolicy::update, &list).await?;
    let locale = current.tenant.default_locale.clone();
    let mut name_i18n = list.name_i18n.clone();
    if let Value::Object(names) = &mut name_i18n {
        names.insert(locale.clone(), name.into());
    }
    update!(list { name_i18n }).await?;
    save_items(list.id, &locale, &input.items).await?;
    Ok(NoContent)
}

/// Elimina un elenco che nessun campo, gruppo o categoria usa; quelli del gestionale restano. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/option-lists/{option_list}", tag = "structure", params(("option_list" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`option_list.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(OptionListPolicy::create, ()).await?;
    let code = removals::code_of("option_list", id).await?;
    removals::refuse_if(SYSTEM_LISTS.contains(&code.as_str()), "option_list.in_use")?;
    removals::remove("option_list", id, "option_list.in_use").await?;
    Ok(NoContent)
}

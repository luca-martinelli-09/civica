//! Gruppi stabili (analisi §5.5): organico della banda, coro, gruppo volontari. Chi ne fa parte
//! ha una posizione presa da un elenco di opzioni (sezioni strumentali, voci, ruoli) e un periodo;
//! un passaggio di gruppo o di posizione chiude il periodo e ne apre uno nuovo, e lo storico resta.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update as save};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::data::standing_groups::StandingGroup;
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, StandingGroupPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct GroupInput {
    pub code: String,
    #[validate(required.message("structure.name_required"))]
    pub name: String,
    pub section_id: Uuid,
    pub position_list_id: Option<Uuid>,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Saved {
    pub id: Uuid,
}

fn check(g: &GroupInput) -> Result<String, AppError> {
    let code = g.code.trim().to_lowercase();
    let ok = !code.is_empty()
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok {
        return Err(AppError::CodeInvalid);
    }
    Ok(code)
}

pub(crate) fn db_error(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    }
}

/// Gruppi stabili, con quanti ne fanno parte oggi. Permesso `person.read`.
#[utoipa::path(get, path = "/standing-groups", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<StandingGroup>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<StandingGroup>>> {
    current.authorize(StandingGroupPolicy::view_any, ()).await?;
    let rows = crate::actions::data::standing_groups::list(&current.tenant.default_locale).await?;
    Ok(Json(rows))
}

/// Nuovo gruppo stabile. Permesso `structure.manage`.
#[utoipa::path(post, path = "/standing-groups", tag = "structure", request_body = GroupInput,
    security(("session" = [])),
    responses((status = 201, body = Saved), (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(g): Valid<GroupInput>,
) -> laravel::Result<Created<Saved>> {
    let code = check(&g)?;
    current.authorize(StandingGroupPolicy::create, ()).await?;
    let id = create!(models::StandingGroup {
        code,
        name_i18n: json!({ current.tenant.default_locale.as_str(): g.name.trim() }),
        section_id: g.section_id,
        position_list_id: g.position_list_id,
        active: g.active,
    })
    .await
    .map_err(db_error)?
    .id;
    Ok(Created(Saved { id }))
}

/// Modifica un gruppo stabile. Permesso `structure.manage`.
#[utoipa::path(put, path = "/standing-groups/{standing_group}", tag = "structure", params(("standing_group" = Uuid, Path)),
    request_body = GroupInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut group: models::StandingGroup,
    Valid(g): Valid<GroupInput>,
) -> laravel::Result<NoContent> {
    let code = check(&g)?;
    current
        .authorize(StandingGroupPolicy::update, &group)
        .await?;
    let mut name_i18n = group.name_i18n.clone();
    if let Value::Object(names) = &mut name_i18n {
        names.insert(current.tenant.default_locale.clone(), g.name.trim().into());
    }
    save!(group {
        code,
        name_i18n,
        section_id: g.section_id,
        position_list_id: g.position_list_id,
        active: g.active,
    })
    .await
    .map_err(db_error)?;
    Ok(NoContent)
}

/// Elimina un gruppo in cui non è mai stato nessuno. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/standing-groups/{standing_group}", tag = "structure", params(("standing_group" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`standing_group.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(StandingGroupPolicy::create, ()).await?;
    let code = removals::code_of("standing_group", id).await?;
    let named = removals::named_in_conditions("person.standing_groups", Some(&code)).await?;
    removals::refuse_if(named, "standing_group.in_use")?;
    removals::remove("standing_group", id, "standing_group.in_use").await?;
    Ok(NoContent)
}

//! Spazi con gerarchia (analisi §5.8): aule, campi, sale, la palestra intera e le sue metà.
//! L'occupazione unica è in `actions::spaces`.

use crate::http::Valid;
use laravel::db::{self, values};
use laravel::http::{Created, Json, NoContent};
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Params};
use serde_json::json;
use uuid::Uuid;

use crate::actions::removals;
use crate::actions::spaces::within;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{self, SpacePolicy};

pub use crate::actions::data::spaces::Space;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct SpaceInput {
    pub section_id: Uuid,
    pub parent_space_id: Option<Uuid>,
    pub code: String,
    pub name: String,
    pub capacity: Option<i32>,
    #[serde(default = "yes")]
    pub active: bool,
}

fn yes() -> bool {
    true
}

/// Spazi dell'ente, in ordine di nome. Permesso `person.read`.
#[utoipa::path(get, path = "/spaces", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<Space>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Space>>> {
    current.authorize(SpacePolicy::view_any, ()).await?;
    let rows = crate::actions::data::spaces::list(&current.tenant.default_locale).await?;
    Ok(Json(rows))
}

fn check(s: &SpaceInput) -> Result<String, AppError> {
    let code = s.code.trim().to_lowercase();
    let code_ok = !code.is_empty()
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !code_ok || s.name.trim().is_empty() || s.capacity.is_some_and(|c| c <= 0) {
        return Err(AppError::SpaceInvalid("codice, nome e capienza".into()));
    }
    Ok(code)
}

fn map_db(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
        _ => e.into(),
    }
}

/// Nuovo spazio, anche dentro un altro. Permesso `structure.manage`.
#[utoipa::path(post, path = "/spaces", tag = "structure", request_body = SpaceInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody, description = "`space.invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(s): Valid<SpaceInput>,
) -> laravel::Result<Created<Saved>> {
    let code = check(&s)?;
    current.authorize(SpacePolicy::manage, ()).await?;
    let id = create!(models::Space {
        section_id: s.section_id,
        parent_space_id: s.parent_space_id,
        code,
        name_i18n: json!({ current.tenant.default_locale.as_str(): s.name.trim() }),
        capacity: s.capacity,
        active: s.active,
    })
    .await
    .map_err(map_db)?
    .id;
    Ok(Created(Saved { id }))
}

/// Modifica uno spazio; uno spazio non può stare dentro sé stesso o un suo sottospazio. Permesso
/// `structure.manage`.
#[utoipa::path(put, path = "/spaces/{space}", tag = "structure", params(("space" = Uuid, Path)), request_body = SpaceInput,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid`"), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(s): Valid<SpaceInput>,
) -> laravel::Result<NoContent> {
    let code = check(&s)?;
    current.authorize(SpacePolicy::manage, ()).await?;
    if let Some(parent) = s.parent_space_id
        && within(id).await?.contains(&parent)
    {
        return Err(AppError::SpaceInvalid("uno spazio non sta dentro sé stesso".into()).into());
    }
    let (locale, name) = (&current.tenant.default_locale, s.name.trim());
    // il nome nella lingua si fonde con le altre lingue nella stessa istruzione
    let done = models::Space::query()
        .filter(models::Space::id.eq(id))
        .update_values(values! {
            section_id: s.section_id,
            parent_space_id: s.parent_space_id,
            code: code,
            name_i18n: db::raw!("name_i18n || jsonb_build_object({locale}::text, {name}::text)"),
            capacity: s.capacity,
            active: s.active,
        })
        .await
        .map_err(map_db)?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

/// Elimina uno spazio mai usato, con i suoi orari e le sue tariffe. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/spaces/{space}", tag = "structure", params(("space" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`space.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(SpacePolicy::manage, ()).await?;
    // gli ingressi registrati andrebbero via con la lista, a cascata
    let entered = crate::actions::data::spaces::has_checkins(id).await?;
    removals::refuse_if(entered, "space.in_use")?;
    removals::remove("space", id, "space.in_use").await?;
    Ok(NoContent)
}

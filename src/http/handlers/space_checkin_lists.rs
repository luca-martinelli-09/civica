//! Le liste d'ingresso di uno spazio.

use laravel::http::{Json, NoContent};
use laravel::prelude::{Authorizable as _, Request};

use crate::actions::checkin::invalid;
use crate::actions::data::checkin_lists::CheckinList;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, SpacePolicy};

#[laravel::input]
#[derive(utoipa::ToSchema)]
pub struct CheckinListInput {
    pub code: String,
    pub name: String,
    #[serde(default = "yes")]
    pub allow_offline: bool,
}

fn yes() -> bool {
    true
}

/// Le liste d'ingresso dello spazio, con passati e attesi di oggi. Permesso `person.read`.
#[utoipa::path(get, path = "/spaces/{space}/checkin-lists", tag = "bookings", params(("space" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<CheckinList>)))]
pub async fn index(
    current: CurrentAccount,
    space: crate::models::Space,
) -> laravel::Result<Json<Vec<CheckinList>>> {
    let space = space.id;
    current.authorize(SpacePolicy::view_any, ()).await?;
    let rows =
        crate::actions::data::space_checkin_lists::list(&current.tenant.default_locale, space)
            .await?;
    Ok(Json(rows))
}

/// Sostituisce le liste dello spazio, per codice: una lista con passaggi non si toglie. Permesso
/// `structure.manage`.
#[utoipa::path(put, path = "/spaces/{space}/checkin-lists", tag = "bookings", params(("space" = Uuid, Path)),
    request_body = Vec<CheckinListInput>, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)")))]
pub async fn update(
    current: CurrentAccount,
    space: crate::models::Space,
    request: Request,
) -> laravel::Result<NoContent> {
    let space = space.id;
    // il corpo è un elenco: niente `Valid`
    let input: Vec<CheckinListInput> = crate::http::json_list(&request)?;
    current.authorize(SpacePolicy::manage, ()).await?;
    let codes: Vec<&str> = input.iter().map(|l| l.code.as_str()).collect();
    let used =
        crate::actions::data::space_checkin_lists::used_outside(space, codes.clone()).await?;
    if let Some(name) = used {
        return Err(invalid(format!("la lista {name} ha già dei passaggi")).into());
    }
    models::CheckinList::query()
        .filter(models::CheckinList::space_id.eq(space))
        .filter(models::CheckinList::code.is_not_in(codes.clone()))
        .delete()
        .await?;
    for l in &input {
        crate::actions::data::space_checkin_lists::upsert(
            space,
            &l.code,
            l.name.trim(),
            l.allow_offline,
        )
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) if db.is_check_violation() => {
                invalid(format!("lista {}: codice e nome", l.code))
            }
            Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
            _ => e.into(),
        })?;
    }
    Ok(NoContent)
}

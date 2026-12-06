//! Le liste d'ingresso di uno spazio.

use crate::sql::Fetch as _;
use laravel::db::{self, col, values};
use laravel::http::{Json, NoContent};
use laravel::prelude::{Authorizable as _, Params, Request};
use uuid::Uuid;

use crate::actions::checkin::invalid;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::checkin_lists::{CheckinList, lists_sql};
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
    // SQL: passati e attesi di oggi, col giorno nell'ora locale (`at time zone`)
    let rows = crate::sql::query_built(&format!(
        "{} where l.space_id = $2 order by l.code",
        lists_sql()
    ))
    .bind(&current.tenant.default_locale)
    .bind(space)
    .all()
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
    Params(space): Params<Uuid>,
    request: Request,
) -> laravel::Result<NoContent> {
    // il corpo è un elenco: niente `Valid`
    crate::http::require_json(request.header("content-type"))?;
    let input: Vec<CheckinListInput> = request.json()?;
    current.authorize(SpacePolicy::manage, ()).await?;
    let codes: Vec<&str> = input.iter().map(|l| l.code.as_str()).collect();
    let used: Option<String> = db::table("checkin_list as l")
        .filter(col("l.space_id").eq(space) & col("l.code").is_not_in(codes.clone()))
        .filter(db::exists(
            db::table("checkin as c").filter(col("c.checkin_list_id").eq(col("l.id"))),
        ))
        .value("l.name")
        .await?;
    if let Some(name) = used {
        return Err(invalid(format!("la lista {name} ha già dei passaggi")).into());
    }
    models::CheckinList::query()
        .filter(models::CheckinList::space_id.eq(space))
        .filter(models::CheckinList::code.is_not_in(codes.clone()))
        .delete()
        .await?;
    for l in &input {
        db::table("checkin_list")
            .upsert(
                values! {
                    space_id: space,
                    code: &l.code,
                    name: l.name.trim(),
                    allow_offline: l.allow_offline,
                },
                ["tenant_id", "space_id", "code"],
                ["name", "allow_offline"],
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

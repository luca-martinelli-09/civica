//! Le persone segnalate oggi da un controllo di coerenza.

use laravel::db::{self, col};
use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::conditions;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::PERSON_READ;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct FlaggedPerson {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
}

/// Persone segnalate oggi da un controllo. Permesso `person.read`.
#[utoipa::path(get, path = "/consistency-checks/{consistency_check}/people", tag = "structure", params(("consistency_check" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<FlaggedPerson>), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn index(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<Vec<FlaggedPerson>>> {
    current.require(PERSON_READ).await?;
    let (condition, params): (Value, Value) = db::table("consistency_check")
        .select(["condition", "params"])
        .filter(col("id").eq(id))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let bound = conditions::bind_params(&condition, &params).map_err(|_| AppError::CheckInvalid)?;
    let persons: Vec<FlaggedPerson> = db::table("person")
        .select(["id", "first_name", "last_name"])
        .filter(col("deleted_at").is_null() & col("merged_into_person_id").is_null())
        .filter(col("deceased_on").is_null())
        .order_by("last_name")
        .order_by("first_name")
        .get()
        .await?;
    let today = crate::tenancy::today().await?;
    let mut flagged = Vec::new();
    // shortcut: i fatti si leggono una persona alla volta; con migliaia di persone servirà
    // leggerli in blocco (o tradurre la condizione in SQL)
    for p in persons {
        let facts = conditions::person_facts(p.id, today).await?;
        if conditions::evaluate(&bound, &facts) {
            flagged.push(p);
        }
    }
    Ok(Json(flagged))
}

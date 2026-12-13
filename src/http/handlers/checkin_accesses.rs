//! I codici d'accesso a scadenza dei volontari di una lista d'ingresso: aprono quella lista e
//! nient'altro, e se ne salva solo l'hash.

use crate::http::Valid;
use chrono::{DateTime, Utc};
use laravel::db::{self, values};
use laravel::http::{Created, Json, NoContent};
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::checkin::{access_hash, invalid};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, SpacePolicy};
use crate::support::time::to_utc;

#[derive(Serialize, utoipa::ToSchema)]
pub struct CheckinAccess {
    pub id: Uuid,
    pub label: String,
    pub valid_from: DateTime<Utc>,
    pub valid_until: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

/// Gli accessi temporanei di una lista. Permesso `structure.manage`.
#[utoipa::path(get, path = "/checkin-lists/{checkin_list}/accesses", tag = "bookings", params(("checkin_list" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<CheckinAccess>)))]
pub async fn index(
    current: CurrentAccount,
    Params(list): Params<Uuid>,
) -> laravel::Result<Json<Vec<CheckinAccess>>> {
    current.authorize(SpacePolicy::manage, ()).await?;
    // la lista non ha un modello da legare alla rotta: se non c'è, 404 come le altre
    if !laravel::db::table("checkin_list")
        .filter(laravel::db::col("id").eq(list))
        .exists()
        .await?
    {
        return Err(AppError::NotFound.into());
    }
    let rows = models::CheckinAccess::query()
        .filter(models::CheckinAccess::checkin_list_id.eq(list))
        .order_by(models::CheckinAccess::valid_from.desc())
        .get()
        .await?
        .into_iter()
        .map(|a| CheckinAccess {
            id: a.id,
            label: a.label,
            valid_from: to_utc(a.valid_from),
            valid_until: to_utc(a.valid_until),
            revoked_at: a.revoked_at.map(to_utc),
        })
        .collect();
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AccessInput {
    /// Chi lo usa (es. "Ingresso nord, Marco").
    pub label: String,
    #[schema(value_type = DateTime<Utc>)]
    pub valid_until: laravel::time::Timestamp,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct NewAccess {
    pub id: Uuid,
    /// Mostrato una volta sola: si salva solo l'hash.
    pub code: String,
}

/// Nuovo codice d'accesso per i volontari della lista. Permesso `structure.manage`.
#[utoipa::path(post, path = "/checkin-lists/{checkin_list}/accesses", tag = "bookings", params(("checkin_list" = Uuid, Path)),
    request_body = AccessInput, security(("session" = [])),
    responses((status = 201, body = NewAccess), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(list): Params<Uuid>,
    Valid(a): Valid<AccessInput>,
) -> laravel::Result<Created<NewAccess>> {
    if a.label.trim().is_empty() || to_utc(a.valid_until) <= crate::support::time::now_utc() {
        return Err(invalid("nome e scadenza futura").into());
    }
    current.authorize(SpacePolicy::manage, ()).await?;
    // 10 caratteri da 32 simboli: 50 bit, e il codice muore alla scadenza
    let code: String = {
        use rand::Rng;
        const ALPHABET: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
        let mut rng = rand::thread_rng();
        (0..10)
            .map(|_| ALPHABET[rng.gen_range(0..ALPHABET.len())] as char)
            .collect()
    };
    let id = create!(models::CheckinAccess {
        checkin_list_id: list,
        label: a.label.trim(),
        code_hash: access_hash(&code),
        valid_until: a.valid_until,
        created_by_account_id: current.id,
    })
    .await?
    .id;
    Ok(Created(NewAccess { id, code }))
}

/// Revoca un codice d'accesso. Permesso `structure.manage`.
#[utoipa::path(post, path = "/checkin-accesses/{checkin_access}/revoke", tag = "bookings", params(("checkin_access" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn revoke(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(SpacePolicy::manage, ()).await?;
    let done = models::CheckinAccess::query()
        .filter(models::CheckinAccess::id.eq(id))
        .filter(models::CheckinAccess::revoked_at.is_null())
        .update_values(values! { revoked_at: db::raw!("now()") })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

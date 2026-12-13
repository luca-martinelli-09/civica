//! La fine di un'assegnazione di ruolo: da oggi resta nello storico (o sparisce se non era ancora
//! cominciata); l'ultimo amministratore non si toglie.

use laravel::db::{self, values};
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use serde_json::json;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{RoleAssignment, RolePolicy};

/// Toglie un ruolo da oggi: l'assegnazione resta nello storico con la data di fine (o sparisce se
/// non era ancora cominciata). L'ultimo amministratore non si toglie. Permesso `role.manage`.
#[utoipa::path(post, path = "/role-assignments/{role_assignment}/ending", tag = "roles", params(("role_assignment" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolto"),
              (status = 400, body = ErrorBody, description = "`role.last_admin`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
// prima si contano gli amministratori bloccandoli, poi si cerca l'assegnazione: niente binding
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(RolePolicy::manage, ()).await?;
    // le assegnazioni del ruolo admin si contano bloccandole: due rimozioni insieme non lasciano l'ente senza
    let last_admin = crate::actions::data::role_assignments::is_last_admin(id).await?;
    if last_admin {
        return Err(AppError::LastAdmin.into());
    }
    let assignment = RoleAssignment::query()
        .filter(RoleAssignment::id.eq(id))
        .filter(db::raw!(
            "valid_to is null or valid_to >= (now() at time zone 'Europe/Rome')::date"
        ))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    // cominciata: resta nello storico, finita ieri; non ancora cominciata: sparisce
    let ended = RoleAssignment::query()
        .filter(RoleAssignment::id.eq(id))
        .filter(db::raw!(
            "valid_from < (now() at time zone 'Europe/Rome')::date"
        ))
        .update_values(
            values! { valid_to: db::raw!("(now() at time zone 'Europe/Rome')::date - 1") },
        )
        .await?;
    if ended == 0 {
        assignment.delete().await?;
    }
    events::emit("role.unassigned", "role_assignment", id, json!({})).await?;
    Ok(NoContent)
}

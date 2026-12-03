//! Le voci delle consegne e degli incarichi delle cariche.

use crate::http::Valid;
use laravel::db::{self, values};
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, GovernancePolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TaskDone {
    pub note: Option<String>,
}

/// Segna fatta una voce. Permesso `governance.manage`.
#[utoipa::path(post, path = "/tasks/{task}/done", tag = "governance", params(("task" = Uuid, Path)),
    request_body = TaskDone, security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn complete(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(t): Valid<TaskDone>,
) -> laravel::Result<NoContent> {
    current.authorize(GovernancePolicy::manage, ()).await?;
    use models::Task as Item;
    let note = t.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    let done = Item::query()
        .filter(Item::id.eq(id) & Item::status.eq("open"))
        .update_values(values! {
            status: "done",
            done_at: laravel::now().timestamp(),
            done_by_person_id: current.person_id,
            note: db::raw!("coalesce({note}, note)"),
        })
        .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

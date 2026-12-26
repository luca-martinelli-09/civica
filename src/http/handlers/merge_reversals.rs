//! L'annullamento di una fusione: le due schede tornano come prima, entro 30 giorni.

use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use serde_json::json;
use uuid::Uuid;

use crate::actions::media;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{Media, PersonMerge, PersonMergePolicy};
use crate::tenancy::start_operation;

/// Annulla una fusione: le due schede tornano come prima. Permesso `person.merge`.
#[utoipa::path(post, path = "/merges/{merge}/reversal", tag = "persons", params(("merge" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Annullata"),
              (status = 404, body = ErrorBody, description = "`not_found`: inesistente, già annullata o scaduta")))]
// la fusione si legge bloccata e solo se ancora annullabile: niente binding del modello
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(PersonMergePolicy::update, ()).await?;
    let mut merge = PersonMerge::query()
        .filter(PersonMerge::id.eq(id) & PersonMerge::is_undoable())
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    update!(merge {
        undone_at: laravel::now().timestamp(),
        undone_by_account_id: current.id,
    })
    .await?;
    let (operation, kept) = (merge.operation_id, merge.kept_person_id);
    start_operation().await?;
    crate::actions::data::merges::undo_operation(operation).await?;
    crate::actions::data::merges::end_reopened_guardianships(id).await?;
    // la copia della foto fatta dalla fusione, che l'audit non vede
    let copies = crate::actions::data::merges::photo_copies(id).await?;
    for copy in copies {
        if let Some(m) = Media::find(copy).await? {
            media::delete(m).await?;
        }
    }
    events::emit(
        "person.merge_undone",
        "person",
        kept,
        json!({"merge_id": id}),
    )
    .await?;
    Ok(NoContent)
}

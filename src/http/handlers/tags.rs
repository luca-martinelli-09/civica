//! Tag della prima nota.

use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use laravel::db;

use crate::actions::ledger::invalid;
use crate::actions::removals;
use crate::actions::statement_lines::parse;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, LedgerPolicy};

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Tag {
    pub id: Uuid,
    pub name: String,
    pub color: Option<String>,
    /// Voce del rendiconto per cassa (modello D): il codice (`in.A4`, da `GET /report-lines`), o il
    /// testo dei tag di prima (`C1 …`), che vale per entrate e uscite.
    pub report_line: Option<String>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TagInput {
    pub name: String,
    pub color: Option<String>,
    pub report_line: Option<String>,
}

/// I tag dell'ente. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/tags", tag = "ledger", security(("session" = [])),
    responses((status = 200, body = Vec<Tag>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Tag>>> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    let rows = models::Tag::query()
        .filter(models::Tag::archived_at.is_null())
        .order_by(db::raw!("lower(name)"))
        .get()
        .await?
        .into_iter()
        .map(|t| Tag {
            id: t.id,
            name: t.name,
            color: t.color,
            report_line: t.report_line,
        })
        .collect();
    Ok(Json(rows))
}

/// Il nome e la voce controllati: la voce dev'essere una di quelle del modello.
fn check(t: &TagInput) -> Result<Option<&str>, AppError> {
    if t.name.trim().is_empty() {
        return Err(invalid("nome del tag"));
    }
    let line = t
        .report_line
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty());
    if line.is_some_and(|l| parse(l, true).is_none() && parse(l, false).is_none()) {
        return Err(invalid("voce del rendiconto"));
    }
    Ok(line)
}

/// Un nuovo tag. Permesso `ledger.manage`.
#[utoipa::path(post, path = "/tags", tag = "ledger", request_body = TagInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(t): Valid<TagInput>,
) -> laravel::Result<Created<crate::http::handlers::structure::Saved>> {
    let line = check(&t)?.map(str::to_owned);
    current.authorize(LedgerPolicy::manage, ()).await?;
    let id = crate::actions::data::tags::upsert(t.name.trim(), t.color, line).await?;
    Ok(Created(crate::http::handlers::structure::Saved { id }))
}

/// Modifica un tag: nome, colore e voce del rendiconto. Permesso `ledger.manage`.
#[utoipa::path(put, path = "/tags/{tag}", tag = "ledger", params(("tag" = Uuid, Path)), request_body = TagInput,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(t): Valid<TagInput>,
) -> laravel::Result<NoContent> {
    let line = check(&t)?.map(str::to_owned);
    current.authorize(LedgerPolicy::manage, ()).await?;
    let mut tag = models::Tag::find(id).await?.ok_or(AppError::NotFound)?;
    update!(tag {
        name: t.name.trim(),
        color: t.color,
        report_line: line,
    })
    .await
    .map_err(|_| invalid("c'è già un tag con questo nome"))?;
    Ok(NoContent)
}

/// Elimina un tag che non è su nessun movimento. Permesso `ledger.manage`.
#[utoipa::path(delete, path = "/tags/{tag}", tag = "ledger", params(("tag" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`tag.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    removals::refuse_if_linked("tag_link", "tag_id", id, "tag.in_use").await?;
    removals::remove("tag", id, "tag.in_use").await?;
    Ok(NoContent)
}

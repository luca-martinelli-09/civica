//! Tag della prima nota.

use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::http::{Created, Json};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use laravel::db;

use crate::actions::ledger::invalid;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{self, LedgerPolicy};

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Tag {
    pub id: Uuid,
    pub name: String,
    pub color: Option<String>,
    /// Voce del rendiconto per cassa (modello D) da proporre nell'esportazione.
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

/// Un nuovo tag. Permesso `ledger.manage`.
#[utoipa::path(post, path = "/tags", tag = "ledger", request_body = TagInput, security(("session" = [])),
    responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(t): Valid<TagInput>,
) -> laravel::Result<Created<crate::http::handlers::structure::Saved>> {
    if t.name.trim().is_empty() {
        return Err(invalid("nome del tag").into());
    }
    current.authorize(LedgerPolicy::manage, ()).await?;
    // SQL: upsert sull'indice parziale `lower(name) where archived_at is null`, con l'id
    let id = crate::sql::query(
        "insert into tag (name, color, report_line) values ($1, $2, $3)
         on conflict (tenant_id, lower(name)) where archived_at is null do update set name = excluded.name
         returning id",
    )
    .bind(t.name.trim())
    .bind(t.color)
    .bind(t.report_line.filter(|r| !r.trim().is_empty())).scalar_one()
    .await?;
    Ok(Created(crate::http::handlers::structure::Saved { id }))
}

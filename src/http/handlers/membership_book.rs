//! Il libro soci da stampare o conservare.

use crate::http::Query;
use axum::response::Response;
use laravel::prelude::{Authorizable as _, Inject};
use uuid::Uuid;

use crate::AppState;
use crate::actions::memberships::{MemberFilters, members_book_table};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{LegalEntity, MembershipPolicy};
use crate::tabular::FileFormat;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct BookQuery {
    pub legal_entity_id: Uuid,
    /// `pdf` (predefinito), `xlsx` o `csv`.
    #[param(inline)]
    #[param(nullable)]
    pub format: Option<FileFormat>,
}

/// Libro soci da stampare o conservare: tutti i soci dell'entità, anche cessati, per numero, o
/// quelli dei filtri dell'elenco (`/members`). Permesso `person.read`.
#[utoipa::path(get, path = "/memberships/book", tag = "members", params(BookQuery, MemberFilters), security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream"),
              (status = 503, body = ErrorBody, description = "`pdf.unavailable`")))]
pub async fn show(
    state: Inject<AppState>,
    current: CurrentAccount,
    Query(q): Query<BookQuery>,
    Query(filters): Query<MemberFilters>,
) -> Result<Response, AppError> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    let table = members_book_table(
        &current.tenant.default_locale,
        q.legal_entity_id,
        Some(&filters),
    )
    .await?;
    let entity = LegalEntity::find_or_fail(q.legal_entity_id).await?.name;
    table
        .download(
            q.format.unwrap_or(FileFormat::Pdf),
            state.pdf_service.as_deref(),
            &format!("Libro soci · {entity}"),
        )
        .await
}

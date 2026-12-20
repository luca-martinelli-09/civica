//! Le esportazioni salvate e le ultime esportazioni (analisi §20.2).

use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::auth::CurrentAccount;
use crate::http::Query;
use crate::models::ExportPolicy;
use crate::pagination::{Page, PageQuery};

pub use crate::actions::data::exports::{ExportRun, ExportTemplate};

#[derive(Serialize, utoipa::ToSchema)]
pub struct Exports {
    pub templates: Vec<ExportTemplate>,
    /// Lo storico delle esportazioni, dalle più recenti, a pagine (`page`, `per_page`).
    pub runs: Page<ExportRun>,
}

/// Esportazioni salvate e una pagina dello storico. Permesso `export.manage`.
#[utoipa::path(get, path = "/exports", tag = "exports", params(PageQuery), security(("session" = [])),
    responses((status = 200, body = Exports)))]
pub async fn index(
    current: CurrentAccount,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Exports>> {
    current.authorize(ExportPolicy::manage, ()).await?;
    let templates = crate::actions::data::exports::templates().await?;
    let (runs, total) = crate::actions::data::exports::runs(&page, current.id).await?;
    Ok(Json(Exports {
        templates,
        runs: page.wrap(runs, total),
    }))
}

//! I modelli di esportazione: una richiesta OData da scaricare subito o da mandare ogni mese per
//! email. Chi salva un elenco pronto (`dataset` = il suo codice) salva la sua richiesta.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::{Created, NoContent};
use laravel::prelude::{Authorizable as _, Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::data::export_templates as data;
use crate::actions::data::export_templates::ExportTemplateInput;
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::ExportPolicy;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::ExportInvalid(why.into())
}

/// Il modello come richiesta (`dataset` = `query`, `filters` = `{"q": …}`): un elenco pronto coi
/// suoi filtri e le sue colonne diventa la richiesta che gli corrisponde.
async fn as_query(
    t: ExportTemplateInput,
    current: &CurrentAccount,
) -> Result<ExportTemplateInput, AppError> {
    if t.dataset == "query" {
        return Ok(t);
    }
    if t.columns.is_empty() || t.columns.iter().any(|c| c.contains('|')) {
        return Err(invalid("nome, colonne e formato"));
    }
    let q =
        crate::actions::exports::list_query(&t.dataset, &t.columns, &t.filters, current.id).await?;
    Ok(ExportTemplateInput {
        dataset: "query".into(),
        filters: serde_json::json!({ "q": q }),
        ..t
    })
}

/// Destinatari puliti e colonne del modello, che sono quelle della richiesta. Chi lo salva deve
/// avere i permessi degli insiemi che la richiesta tocca.
async fn check(
    t: &ExportTemplateInput,
    current: &CurrentAccount,
) -> Result<(Vec<String>, Vec<String>), AppError> {
    let text = crate::actions::exports::query_text(&t.filters)?;
    let columns = crate::actions::odata::check(text, current.id).await?.1;
    if t.name.trim().is_empty() || !["xlsx", "csv"].contains(&t.format.as_str()) {
        return Err(invalid("nome, colonne e formato"));
    }
    let recipients: Vec<String> = t
        .recipients
        .iter()
        .map(|r| r.trim().to_lowercase())
        .filter(|r| !r.is_empty())
        .collect();
    if recipients.iter().any(|r| !r.contains('@')) {
        return Err(invalid("destinatari"));
    }
    match t.schedule_day {
        Some(d) if !(1..=28).contains(&d) => Err(invalid("giorno dell'invio (1–28)")),
        Some(_) if recipients.is_empty() => {
            Err(invalid("l'invio programmato vuole un destinatario"))
        }
        _ => Ok((recipients, columns)),
    }
}

/// Un nuovo modello di esportazione. Permesso `export.manage`.
#[utoipa::path(post, path = "/export-templates", tag = "exports", request_body = ExportTemplateInput,
    security(("session" = [])), responses((status = 201, body = Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Valid(t): Valid<ExportTemplateInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(ExportPolicy::manage, ()).await?;
    let t = as_query(t, &current).await?;
    let (recipients, columns) = check(&t, &current).await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let id = data::insert(&t, &columns, &recipients, origin, current.id).await?;
    Ok(Created(Saved { id }))
}

/// Modifica un modello di esportazione. Permesso `export.manage`.
#[utoipa::path(put, path = "/export-templates/{export_template}", tag = "exports", params(("export_template" = Uuid, Path)),
    request_body = ExportTemplateInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(id): Params<Uuid>,
    Valid(t): Valid<ExportTemplateInput>,
) -> laravel::Result<NoContent> {
    current.authorize(ExportPolicy::manage, ()).await?;
    let t = as_query(t, &current).await?;
    let (recipients, columns) = check(&t, &current).await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let done = data::update(id, &t, &columns, &recipients, origin, current.id).await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

/// Elimina un modello di esportazione, con le sue esecuzioni. Permesso `export.manage`.
#[utoipa::path(delete, path = "/export-templates/{export_template}", tag = "exports", params(("export_template" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(ExportPolicy::manage, ()).await?;
    removals::remove("export_template", id, "in_use").await?;
    Ok(NoContent)
}

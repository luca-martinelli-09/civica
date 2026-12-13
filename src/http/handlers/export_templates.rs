//! I modelli di esportazione: un elenco del catalogo (`lists`) con filtri, colonne e ordine scelti,
//! da scaricare subito o da mandare ogni mese per email.

use crate::http::Valid;
use axum::http::HeaderMap;
use axum::response::Response;
use laravel::http::{Created, NoContent};
use laravel::prelude::{Authorizable as _, Inject, Params};
use uuid::Uuid;

use crate::AppState;
use crate::actions::data::export_templates as data;
use crate::actions::data::export_templates::ExportTemplateInput;
use crate::actions::exports::{build, file};
use crate::actions::lists::ListParams;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::ExportPolicy;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::ExportInvalid(why.into())
}

/// Destinatari puliti e colonne del modello. Chi lo salva deve poter vedere i dati che contiene:
/// l'elenco col suo permesso, la richiesta (`dataset` = `query`, `filters` = `{"q": …}`) con i
/// permessi degli insiemi che tocca; le colonne di una richiesta sono le sue.
async fn check(
    t: &ExportTemplateInput,
    current: &CurrentAccount,
) -> Result<(Vec<String>, Vec<String>), AppError> {
    let columns = if t.dataset == "query" {
        let text = crate::actions::exports::query_text(&t.filters)?;
        crate::actions::odata::check(text, current.id).await?.1
    } else {
        current
            .require(crate::actions::lists::info(&t.dataset)?.permission)
            .await?;
        if serde_json::from_value::<ListParams>(t.filters.clone()).is_err() {
            return Err(invalid("filtri"));
        }
        t.columns.clone()
    };
    if t.name.trim().is_empty()
        || columns.is_empty()
        || columns.iter().any(|c| c.contains('|'))
        || !["xlsx", "csv"].contains(&t.format.as_str())
    {
        return Err(invalid("nome, colonne e formato"));
    }
    if !t.filters.is_object() {
        return Err(invalid("filtri"));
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
    let (recipients, columns) = check(&t, &current).await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let done = data::update(id, &t, &columns, &recipients, origin).await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

/// Il file del modello, generato ora. Permesso `export.manage`.
#[utoipa::path(get, path = "/export-templates/{export_template}/file", tag = "exports", params(("export_template" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn download(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Response> {
    current.authorize(ExportPolicy::manage, ()).await?;
    let (name, kind, data, _) = build(id, current.id).await?;
    data::audit_export(current.id, id).await?;
    Ok(file(name, kind, data))
}

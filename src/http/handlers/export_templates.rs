//! I modelli di esportazione: un elenco del catalogo (`lists`) con filtri, colonne e ordine scelti,
//! da scaricare subito o da mandare ogni mese per email.

use crate::http::Valid;
use axum::http::HeaderMap;
use axum::response::Response;
use laravel::db::{self, values};
use laravel::http::{Created, NoContent};
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::actions::exports::{build, file};
use crate::actions::lists::ListParams;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::ExportPolicy;
use crate::sql::Fetch as _;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::ExportInvalid(why.into())
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ExportTemplateInput {
    pub name: String,
    pub dataset: String,
    pub columns: Vec<String>,
    #[schema(value_type = Object)]
    #[serde(default = "empty")]
    pub filters: Value,
    pub format: String,
    pub schedule_day: Option<i16>,
    #[serde(default)]
    pub recipients: Vec<String>,
}

fn empty() -> Value {
    json!({})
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
    // SQL: colonne e destinatari sono array jsonb
    let id = crate::sql::query(
        "insert into export_template (name, dataset, columns, filters, format, schedule_day, recipients, origin, created_by_account_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9) returning id",
    )
    .bind(t.name.trim())
    .bind(&t.dataset)
    .bind(serde_json::json!(columns))
    .bind(&t.filters)
    .bind(&t.format)
    .bind(t.schedule_day)
    .bind(serde_json::json!(recipients))
    .bind(origin)
    .bind(current.id).scalar_one()
    .await?;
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
    // SQL: colonne e destinatari sono array jsonb
    let done = crate::sql::query(
        "update export_template set name = $2, dataset = $3, columns = $4, filters = $5, format = $6,
                schedule_day = $7, recipients = $8, origin = $9
         where id = $1",
    )
    .bind(id)
    .bind(t.name.trim())
    .bind(&t.dataset)
    .bind(serde_json::json!(columns))
    .bind(&t.filters)
    .bind(&t.format)
    .bind(t.schedule_day)
    .bind(serde_json::json!(recipients))
    .bind(origin).exec()
    .await?;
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
    db::table("audit_log")
        .insert(values! {
            account_id: current.id,
            action: "export",
            entity: "export_template",
            entity_id: id,
        })
        .await?;
    Ok(file(name, kind, data))
}

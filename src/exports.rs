//! Esportazioni salvate (analisi §20.2): un elenco del catalogo (`lists`) con filtri, colonne e
//! ordine scelti, da scaricare subito, da preparare in background o da mandare ogni mese per email
//! (l'elenco per l'assicurazione). Il file resta sul server: l'email porta un link con un token monouso nell'hash, che scade dopo 7
//! giorni, e la pagina delle esportazioni tiene lo storico.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::db::{self, Condition, col, values};
use laravel::model::{create, update};
use laravel::time::{Dates as _, ToSpan as _};

use crate::AppState;
use crate::actions::lists::ListParams;
use crate::auth::{CurrentAccount, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
use crate::models::{ExportPolicy, ExportRun as Run};
use crate::support::time::from_naive;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::ExportInvalid(why.into())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ExportTemplate {
    pub id: Uuid,
    pub name: String,
    /// Codice dell'elenco del catalogo (`lists`).
    pub dataset: String,
    /// Intestazioni delle colonne, in ordine.
    pub columns: Vec<String>,
    #[schema(value_type = Object)]
    pub filters: Value,
    /// `xlsx` o `csv`.
    pub format: String,
    /// Giorno del mese dell'invio, se programmato.
    pub schedule_day: Option<i16>,
    pub recipients: Vec<String>,
    pub last_sent_on: Option<NaiveDate>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Exports {
    pub templates: Vec<ExportTemplate>,
    pub runs: Vec<ExportRun>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ExportRun {
    pub id: Uuid,
    pub export_template_id: Uuid,
    pub template_name: String,
    /// `manual` o `schedule`.
    pub trigger: String,
    /// `queued`, `done`, `failed`.
    pub status: String,
    pub rows: Option<i32>,
    pub file_name: Option<String>,
    pub error: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

/// Esportazioni salvate e ultime esportazioni. Permesso `export.manage`.
#[utoipa::path(get, path = "/exports", tag = "exports", security(("session" = [])),
    responses((status = 200, body = Exports)))]
pub async fn overview(current: CurrentAccount) -> Result<Json<Exports>, AppError> {
    current.authorize(ExportPolicy::manage, ()).await?;
    // SQL: colonne e destinatari sono array di testo, che il query builder non legge
    let templates = crate::sql::query(
        "select id, name, dataset, columns, filters, format, schedule_day, recipients, last_sent_on
         from export_template order by lower(name)",
    )
    .all()
    .await?;
    // SQL: il nome del modello da un'altra tabella, date del contratto
    let runs = crate::sql::query(
        "select r.id, r.export_template_id, t.name as template_name, r.trigger, r.status, r.rows, r.file_name,
                r.error, r.created_at
         from export_run r join export_template t on t.tenant_id = r.tenant_id and t.id = r.export_template_id
         order by r.created_at desc limit 30",
    ).all()
    .await?;
    Ok(Json(Exports { templates, runs }))
}

#[derive(Deserialize, utoipa::ToSchema)]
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

fn check(t: &ExportTemplateInput) -> Result<Vec<String>, AppError> {
    crate::actions::lists::info(&t.dataset)?;
    if t.name.trim().is_empty()
        || t.columns.is_empty()
        || t.columns.iter().any(|c| c.contains('|'))
        || !["xlsx", "csv"].contains(&t.format.as_str())
    {
        return Err(invalid("nome, colonne e formato"));
    }
    if !t.filters.is_object() || serde_json::from_value::<ListParams>(t.filters.clone()).is_err() {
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
        _ => Ok(recipients),
    }
}

/// Un nuovo modello di esportazione. Permesso `export.manage`.
#[utoipa::path(post, path = "/export-templates", tag = "exports", request_body = ExportTemplateInput,
    security(("session" = [])), responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Json(t): Json<ExportTemplateInput>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    let recipients = check(&t)?;
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    current.authorize(ExportPolicy::manage, ()).await?;
    // SQL: colonne e destinatari sono array di testo
    let id = crate::sql::query(
        "insert into export_template (name, dataset, columns, filters, format, schedule_day, recipients, origin, created_by_account_id)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9) returning id",
    )
    .bind(t.name.trim())
    .bind(&t.dataset)
    .bind(&t.columns)
    .bind(&t.filters)
    .bind(&t.format)
    .bind(t.schedule_day)
    .bind(&recipients)
    .bind(origin)
    .bind(current.id).scalar_one()
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id }),
    ))
}

/// Modifica un modello di esportazione. Permesso `export.manage`.
#[utoipa::path(put, path = "/export-templates/{export_template}", tag = "exports", params(("export_template" = Uuid, Path)),
    request_body = ExportTemplateInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(t): Json<ExportTemplateInput>,
) -> Result<StatusCode, AppError> {
    let recipients = check(&t)?;
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    current.authorize(ExportPolicy::manage, ()).await?;
    // SQL: colonne e destinatari sono array di testo
    let done = crate::sql::query(
        "update export_template set name = $2, dataset = $3, columns = $4, filters = $5, format = $6,
                schedule_day = $7, recipients = $8, origin = $9
         where id = $1",
    )
    .bind(id)
    .bind(t.name.trim())
    .bind(&t.dataset)
    .bind(&t.columns)
    .bind(&t.filters)
    .bind(&t.format)
    .bind(t.schedule_day)
    .bind(&recipients)
    .bind(origin).exec()
    .await?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Il file del modello, generato ora. Permesso `export.manage`.
#[utoipa::path(get, path = "/export-templates/{export_template}/file", tag = "exports", params(("export_template" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn download(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<Response, AppError> {
    current.authorize(ExportPolicy::manage, ()).await?;
    let (name, kind, data, _) = build(id).await?;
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

fn file(name: String, kind: String, data: Vec<u8>) -> Response {
    (
        [
            (header::CONTENT_TYPE, kind),
            (
                header::CONTENT_DISPOSITION,
                format!(
                    "attachment; filename=\"{}\"",
                    name.replace(['"', '\\', '\r', '\n'], "_")
                ),
            ),
        ],
        data,
    )
        .into_response()
}

/// Genera il file del modello: nome, tipo, byte e righe.
async fn build(id: Uuid) -> Result<(String, String, Vec<u8>, i32), AppError> {
    // SQL: le colonne sono un array di testo
    let (name, code, columns, filters, format): (String, String, Vec<String>, Value, String) =
        crate::sql::query(
            "select name, dataset, columns, filters, format from export_template where id = $1",
        )
        .bind(id)
        .optional()
        .await?
        .ok_or(AppError::NotFound)?;
    let today = crate::tenancy::today().await?;
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let locale: String = db::table("platform.tenant")
        .filter(db::raw!("id = app_tenant()"))
        .value("default_locale")
        .await?
        .ok_or_else(|| AppError::Internal("ente".into()))?;
    let params = ListParams {
        columns: Some(columns.join("|")),
        ..serde_json::from_value(filters).map_err(|_| invalid("filtri"))?
    };
    let t = crate::actions::lists::shape(
        crate::actions::lists::build(None, &locale, &code, &params).await?,
        &params,
    );
    let rows = t.rows.len() as i32;
    let file_name = format!("{slug}-{today}.{format}");
    Ok(if format == "csv" {
        (
            file_name,
            "text/csv; charset=utf-8".into(),
            t.to_csv()?,
            rows,
        )
    } else {
        (
            file_name,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".into(),
            t.to_xlsx()?,
            rows,
        )
    })
}

/// Prepara il file in background: compare fra le esportazioni quando è pronto.
/// Permesso `export.manage`.
#[utoipa::path(post, path = "/export-templates/{export_template}/runs", tag = "exports", params(("export_template" = Uuid, Path)),
    security(("session" = [])), responses((status = 201, body = crate::http::handlers::structure::Saved), (status = 404, body = ErrorBody)))]
pub async fn queue(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<crate::http::handlers::structure::Saved>), AppError> {
    current.authorize(ExportPolicy::manage, ()).await?;
    // un modello che non c'è lo rifiuta la chiave esterna
    let run = create!(Run {
        export_template_id: id,
        trigger: "manual",
        created_by_account_id: current.id,
    })
    .await
    .map_err(|e| match crate::sql::is_foreign_key_violation(&e) {
        true => AppError::NotFound,
        false => e.into(),
    })?
    .id;
    crate::jobs::BuildExport {
        tenant: current.tenant.id,
        run_id: run,
    }
    .dispatch()
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::http::handlers::structure::Saved { id: run }),
    ))
}

/// Genera il file di un'esportazione in coda (job `BuildExport`, nella transazione dell'ente).
pub async fn build_run(run: Uuid) -> laravel::Result<()> {
    let Some(queued) = Run::query()
        .filter(Run::id.eq(run) & Run::status.eq("queued"))
        .first()
        .await?
    else {
        return Ok(()); // già fatta da un tentativo precedente
    };
    let tenant = queued.tenant_id;
    let built = match build(queued.export_template_id).await {
        Ok((name, kind, data, rows)) => crate::files::put(tenant, "esportazioni", &data)
            .await
            .map(|path| (name, kind, path, rows)),
        Err(e) => Err(e),
    };
    let this = Run::query().filter(Run::id.eq(run));
    match built {
        Ok((name, kind, path, rows)) => {
            update!(this {
                status: "done",
                file_name: name,
                content_type: kind,
                path,
                rows,
            })
            .await?
        }
        Err(e) => {
            update!(this {
                status: "failed",
                error: e.to_string(),
            })
            .await?
        }
    };
    Ok(())
}

/// Il file di un'esportazione pronta. Permesso `export.manage`.
#[utoipa::path(get, path = "/export-runs/{export_run}/file", tag = "exports", params(("export_run" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn run_file(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<Response, AppError> {
    current.authorize(ExportPolicy::manage, ()).await?;
    let (name, kind, data) = done_file(current.tenant.id, Run::id.eq(id)).await?;
    Ok(file(name, kind, data))
}

async fn done_file(tenant: Uuid, filter: Condition) -> Result<(String, String, Vec<u8>), AppError> {
    let run = Run::query()
        .filter(filter & Run::status.eq("done"))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let data = crate::files::get(
        tenant,
        "esportazioni",
        run.path.as_deref().unwrap_or_default(),
    )
    .await?;
    Ok((
        run.file_name.unwrap_or_default(),
        run.content_type.unwrap_or_default(),
        data,
    ))
}

/// Il file dal link dell'email, finché il token non scade. Pubblica, senza accesso.
#[utoipa::path(get, path = "/public/exports/{token}", tag = "public", params(("token" = String, Path)),
    responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn public_file(
    tenant: crate::tenancy::Tenant,
    Path(token): Path<String>,
) -> Result<Response, AppError> {
    // la scadenza sull'ora del database
    let (name, kind, data) = done_file(
        tenant.id,
        Run::token_hash.eq(token_hash(&token)) & db::raw!("expires_at > now()"),
    )
    .await?;
    Ok(file(name, kind, data))
}

/// Gli invii mensili del giorno: per ogni modello programmato, una volta al giorno, il file e
/// un'email con il link a ogni destinatario. La chiama il worker ogni ora.
pub async fn send_scheduled() -> Result<usize, AppError> {
    let tenants: Vec<(Uuid, String, String)> = db::table("platform.tenant")
        .select(["id", "name", "default_locale"])
        .filter(col("status").eq("active"))
        .get()
        .await?;
    let today = crate::tenancy::today_offline();
    let mut sent = 0;
    for (tenant, tenant_name, locale) in tenants {
        let one = crate::tenancy::run(tenant, async || {
            // SQL: i destinatari sono un array di testo; `for update skip locked`
            let due: Vec<(Uuid, String, Vec<String>, String)> = crate::sql::query(
                "select id, name, recipients, origin from export_template
                 where schedule_day = $1 and (last_sent_on is null or last_sent_on < $2)
                 for update skip locked",
            )
            .bind(today.day() as i16)
            .bind(today).all()
            .await?;
            for (id, name, recipients, origin) in due {
                let (file_name, kind, data, rows) = build(id).await?;
                let path = crate::files::put(tenant, "esportazioni", &data).await?;
                let token = new_token();
                create!(Run {
                    export_template_id: id,
                    trigger: "schedule",
                    status: "done",
                    rows,
                    file_name,
                    content_type: kind,
                    path,
                    token_hash: token_hash(&token),
                    expires_at: laravel::now().plus(7.days()),
                })
                .await?;
                for to in &recipients {
                    enqueue_email(
                        NewEmail {
                            person_id: None,
                            recipient: to,
                            template: "export-ready",
                            locale: &locale,
                            payload: json!({"name": name, "rows": rows.to_string(), "tenant": tenant_name,
                                            "secret_link": format!("{origin}/api/public/exports/{token}")}),
                        },
                    )
                    .await?;
                }
                db::table("export_template")
                    .filter(col("id").eq(id))
                    .update(values! { last_sent_on: from_naive(today) })
                    .await?;
                sent += 1;
            }
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "esportazioni programmate", one);
    }
    Ok(sent)
}

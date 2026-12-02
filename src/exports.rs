//! Esportazioni salvate (analisi §20.2): un elenco del catalogo (`lists`) con filtri, colonne e
//! ordine scelti, da scaricare subito, da preparare in background o da mandare ogni mese per email
//! (l'elenco per l'assicurazione). Il file resta sul server: l'email porta un link con un token monouso nell'hash, che scade dopo 7
//! giorni, e la pagina delle esportazioni tiene lo storico.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::AppState;
use crate::auth::{CurrentAccount, new_token, token_hash};
use crate::error::{AppError, ErrorBody};
use crate::lists::ListParams;
use crate::messages::{NewEmail, enqueue_email};
use crate::permissions::EXPORT_MANAGE;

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
pub async fn overview(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Exports>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, EXPORT_MANAGE).await?;
    let templates = sqlx::query_as(
        "select id, name, dataset, columns, filters, format, schedule_day, recipients, last_sent_on
         from export_template order by lower(name)",
    )
    .fetch_all(&mut *tx)
    .await?;
    let runs = sqlx::query_as(
        "select r.id, r.export_template_id, t.name as template_name, r.trigger, r.status, r.rows, r.file_name,
                r.error, r.created_at
         from export_run r join export_template t on t.tenant_id = r.tenant_id and t.id = r.export_template_id
         order by r.created_at desc limit 30",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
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
    crate::lists::info(&t.dataset)?;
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
    security(("session" = [])), responses((status = 201, body = crate::structure::Saved), (status = 400, body = ErrorBody)))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Json(t): Json<ExportTemplateInput>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    let recipients = check(&t)?;
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, EXPORT_MANAGE).await?;
    let id = sqlx::query_scalar(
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
    .bind(current.id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(crate::structure::Saved { id })))
}

/// Modifica un modello di esportazione. Permesso `export.manage`.
#[utoipa::path(put, path = "/export-templates/{id}", tag = "exports", params(("id" = Uuid, Path)),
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
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, EXPORT_MANAGE).await?;
    let done = sqlx::query(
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
    .bind(origin)
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Il file del modello, generato ora. Permesso `export.manage`.
#[utoipa::path(get, path = "/export-templates/{id}/file", tag = "exports", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn download(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, EXPORT_MANAGE).await?;
    let (name, kind, data, _) = build(&mut tx, id).await?;
    sqlx::query("insert into audit_log (account_id, action, entity, entity_id) values ($1, 'export', 'export_template', $2)")
        .bind(current.id)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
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
async fn build(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<(String, String, Vec<u8>, i32), AppError> {
    let (name, code, columns, filters, format): (String, String, Vec<String>, Value, String) =
        sqlx::query_as(
            "select name, dataset, columns, filters, format from export_template where id = $1",
        )
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(AppError::NotFound)?;
    let today = crate::tenancy::today(conn).await?;
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let locale: String =
        sqlx::query_scalar("select default_locale from platform.tenant where id = app_tenant()")
            .fetch_one(&mut *conn)
            .await?;
    let params = ListParams {
        columns: Some(columns.join("|")),
        ..serde_json::from_value(filters).map_err(|_| invalid("filtri"))?
    };
    let t = crate::lists::shape(
        crate::lists::build(conn, None, &locale, &code, &params).await?,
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
#[utoipa::path(post, path = "/export-templates/{id}/runs", tag = "exports", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 201, body = crate::structure::Saved), (status = 404, body = ErrorBody)))]
pub async fn queue(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<(StatusCode, Json<crate::structure::Saved>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, EXPORT_MANAGE).await?;
    let run: Uuid = sqlx::query_scalar(
        "insert into export_run (export_template_id, trigger, created_by_account_id)
         select id, 'manual', $2 from export_template where id = $1 returning id",
    )
    .bind(id)
    .bind(current.id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    sqlx::query(
        "insert into platform.job (tenant_id, kind, payload) values (app_tenant(), 'export', $1)",
    )
    .bind(json!({ "run_id": run }))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(crate::structure::Saved { id: run }),
    ))
}

/// Il job del worker: genera il file di un'esportazione in coda.
pub async fn run_job(pool: &PgPool, tenant: Uuid, payload: &Value) -> Result<(), String> {
    let run: Uuid = payload
        .get("run_id")
        .and_then(Value::as_str)
        .and_then(|s| s.parse().ok())
        .ok_or("run_id mancante")?;
    let mut tx = crate::tenancy::begin(pool, tenant)
        .await
        .map_err(|e| e.to_string())?;
    let template: Uuid = sqlx::query_scalar(
        "select export_template_id from export_run where id = $1 and status = 'queued'",
    )
    .bind(run)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| e.to_string())?
    .ok_or("esportazione già fatta")?;
    match build(&mut tx, template).await {
        Ok((name, kind, data, rows)) => sqlx::query(
            "update export_run set status = 'done', file_name = $2, content_type = $3, data = $4, rows = $5 where id = $1",
        )
        .bind(run)
        .bind(name)
        .bind(kind)
        .bind(data)
        .bind(rows),
        Err(e) => sqlx::query("update export_run set status = 'failed', error = $2 where id = $1")
            .bind(run)
            .bind(e.to_string()),
    }
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    tx.commit().await.map_err(|e| e.to_string())
}

/// Il file di un'esportazione pronta. Permesso `export.manage`.
#[utoipa::path(get, path = "/export-runs/{id}/file", tag = "exports", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn run_file(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, EXPORT_MANAGE).await?;
    let (name, kind, data) = done_file(&mut tx, "id = $1", id).await?;
    tx.commit().await?;
    Ok(file(name, kind, data))
}

async fn done_file<T>(
    conn: &mut PgConnection,
    filter: &'static str,
    key: T,
) -> Result<(String, String, Vec<u8>), AppError>
where
    T: for<'q> sqlx::Encode<'q, sqlx::Postgres> + sqlx::Type<sqlx::Postgres> + Send,
{
    sqlx::query_as(&format!(
        "select file_name, content_type, data from export_run where {filter} and status = 'done'"
    ))
    .bind(key)
    .fetch_optional(conn)
    .await?
    .ok_or(AppError::NotFound)
}

/// Il file dal link dell'email, finché il token non scade. Pubblica, senza accesso.
#[utoipa::path(get, path = "/public/exports/{token}", tag = "public", params(("token" = String, Path)),
    responses((status = 200, body = Vec<u8>), (status = 404, body = ErrorBody)))]
pub async fn public_file(
    State(state): State<AppState>,
    tenant: crate::tenancy::Tenant,
    Path(token): Path<String>,
) -> Result<Response, AppError> {
    let mut tx = crate::tenancy::begin(&state.pool, tenant.id).await?;
    let (name, kind, data) = done_file(
        &mut tx,
        "token_hash = $1 and expires_at > now()",
        token_hash(&token),
    )
    .await?;
    tx.commit().await?;
    Ok(file(name, kind, data))
}

/// Gli invii mensili del giorno: per ogni modello programmato, una volta al giorno, il file e
/// un'email con il link a ogni destinatario. La chiama il worker ogni ora.
pub async fn send_scheduled(pool: &PgPool) -> Result<usize, AppError> {
    let tenants: Vec<(Uuid, String, String)> = sqlx::query_as(
        "select id, name, default_locale from platform.tenant where status = 'active'",
    )
    .fetch_all(pool)
    .await?;
    let today = crate::tenancy::today_offline();
    let mut sent = 0;
    for (tenant, tenant_name, locale) in tenants {
        let one = async {
            let mut tx = crate::tenancy::begin(pool, tenant).await?;
            let due: Vec<(Uuid, String, Vec<String>, String)> = sqlx::query_as(
                "select id, name, recipients, origin from export_template
                 where schedule_day = $1 and (last_sent_on is null or last_sent_on < $2)
                 for update skip locked",
            )
            .bind(today.day() as i16)
            .bind(today)
            .fetch_all(&mut *tx)
            .await?;
            for (id, name, recipients, origin) in due {
                let (file_name, kind, data, rows) = build(&mut tx, id).await?;
                let token = new_token();
                sqlx::query(
                    "insert into export_run (export_template_id, trigger, status, rows, file_name, content_type, data,
                                             token_hash, expires_at)
                     values ($1, 'schedule', 'done', $2, $3, $4, $5, $6, now() + interval '7 days')",
                )
                .bind(id)
                .bind(rows)
                .bind(file_name)
                .bind(kind)
                .bind(data)
                .bind(token_hash(&token))
                .execute(&mut *tx)
                .await?;
                for to in &recipients {
                    enqueue_email(
                        &mut tx,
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
                sqlx::query("update export_template set last_sent_on = $2 where id = $1")
                    .bind(id)
                    .bind(today)
                    .execute(&mut *tx)
                    .await?;
                sent += 1;
            }
            tx.commit().await?;
            Ok::<_, AppError>(())
        }
        .await;
        crate::tenancy::logged(tenant, "esportazioni programmate", one);
    }
    Ok(sent)
}

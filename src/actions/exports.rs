//! Esportazioni salvate (analisi §20.2): il file di un modello (una richiesta OData), preparato in background o mandato ogni mese per email (l'elenco per
//! l'assicurazione). Il file resta sul server: l'email porta un link con un token casuale
//! nell'hash, che scade dopo 7 giorni.

use crate::sql::Fetch as _;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use chrono::Datelike;
use serde_json::{Value, json};
use uuid::Uuid;

use laravel::db::{self, Condition, col, values};
use laravel::model::{create, update};
use laravel::time::{Dates as _, ToSpan as _};

use crate::actions::lists::ListParams;
use crate::auth::{new_token, token_hash};
use crate::error::AppError;
use crate::messages::{NewEmail, enqueue_email};
use crate::models::ExportRun as Run;
use crate::support::time::from_naive;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::ExportInvalid(why.into())
}

pub(crate) fn file(name: String, kind: String, data: Vec<u8>) -> Response {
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

/// Il testo della richiesta OData di un modello `query` (nei filtri, `{"q": …}`).
pub(crate) fn query_text(filters: &Value) -> Result<&str, AppError> {
    filters
        .get("q")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("richiesta"))
}

/// La richiesta OData di un elenco pronto salvato col suo codice, i filtri e le colonne scelte: i
/// modelli di prima che gli elenchi fossero richieste, e chi salva ancora così.
pub(crate) async fn list_query(
    code: &str,
    columns: &[String],
    filters: &Value,
    account: Uuid,
) -> Result<String, AppError> {
    let list = crate::actions::lists::info(code)?;
    if !crate::permissions::has(account, list.permission).await? {
        return Err(AppError::Forbidden(list.permission));
    }
    let params = ListParams {
        columns: Some(columns.join("|")),
        ..serde_json::from_value(filters.clone()).map_err(|_| invalid("filtri"))?
    };
    Ok(crate::actions::lists::request(list, account, &params)
        .await?
        .q)
}

/// Un modello di prima: id, nome, elenco, colonne, filtri e autore.
type OldRow = (
    Uuid,
    String,
    String,
    crate::sql::Jsonb<Vec<String>>,
    Value,
    Option<Uuid>,
);

/// Converte in richieste OData i modelli dell'ente salvati col codice di un elenco, coi permessi di
/// chi li ha creati; ciò che c'era prima resta in `filters.before`, per tornare indietro. Quelli che
/// non si convertono (autore senza permesso) restano com'erano: nome e motivo.
pub async fn to_queries() -> Result<(usize, Vec<(String, String)>), AppError> {
    // SQL: le colonne sono un array jsonb
    let old: Vec<OldRow> = crate::sql::query(
        "select id, name, dataset, columns, filters, created_by_account_id from export_template
         where dataset <> 'query' order by name",
    )
    .all()
    .await?;
    let (mut done, mut left) = (0, vec![]);
    for (id, name, code, columns, filters, author) in old {
        let Some(author) = author else {
            left.push((name, "modello senza autore".into()));
            continue;
        };
        crate::tenancy::act_as(author, None).await?;
        let q = match list_query(&code, &columns.0, &filters, author).await {
            Ok(q) => q,
            Err(e) => {
                left.push((name, e.to_string()));
                continue;
            }
        };
        let before = json!({"dataset": code, "columns": columns.0, "filters": filters});
        // SQL: i filtri sono un jsonb
        crate::sql::query(
            "update export_template set dataset = 'query', filters = $2 where id = $1",
        )
        .bind(id)
        .bind(json!({"q": q, "before": before}))
        .exec()
        .await?;
        done += 1;
    }
    Ok((done, left))
}

/// La stessa richiesta, portata e configurazione devono valere in coda, alla
/// generazione e al ritiro. I file precedenti al vincolo vanno rigenerati.
struct Template {
    name: String,
    format: String,
    q: String,
    authorization_hash: Vec<u8>,
}

async fn template(id: Uuid, account: Uuid) -> Result<Template, AppError> {
    let permission = crate::permissions::EXPORT_MANAGE;
    let active = db::table("account")
        .filter(col("id").eq(account) & col("status").eq("active"))
        .exists()
        .await?;
    if !active || !crate::permissions::has(account, permission).await? {
        return Err(AppError::Forbidden(permission));
    }
    // SQL: fotografia atomica del modello (esclusa la data dell'ultimo invio) e della portata RLS.
    let (name, code, columns, filters, format, version, reach): (
        String,
        String,
        crate::sql::Jsonb<Vec<String>>,
        Value,
        String,
        Value,
        String,
    ) = crate::sql::query(
        "select name, dataset, columns, filters, format,
            to_jsonb(t) - 'last_sent_on', coalesce(current_setting('app.reach',true),'')
            from export_template t where id=$1 for share",
    )
    .bind(id)
    .optional()
    .await?
    .ok_or(AppError::NotFound)?;
    // un modello tornato da un archivio di prima delle richieste
    let q = if code == "query" {
        query_text(&filters)?.to_owned()
    } else {
        list_query(&code, &columns.0, &filters, account).await?
    };
    let authorization_hash = token_hash(&json!([account, version, reach, q]).to_string());
    Ok(Template {
        name,
        format,
        q,
        authorization_hash,
    })
}

pub(crate) async fn authorization(id: Uuid, account: Uuid) -> Result<Vec<u8>, AppError> {
    let t = template(id, account).await?;
    crate::actions::odata::check(&t.q, account).await?;
    Ok(t.authorization_hash)
}

async fn authorize_run(run: &Run) -> Result<Uuid, AppError> {
    let account = run.created_by_account_id.ok_or(AppError::NotFound)?;
    crate::tenancy::act_as(account, None).await?;
    let current = authorization(run.export_template_id, account).await?;
    if run.authorization_hash.as_ref() != Some(&current) {
        return Err(AppError::Forbidden(crate::permissions::EXPORT_MANAGE));
    }
    Ok(account)
}

pub(crate) async fn build(
    id: Uuid,
    account: Uuid,
) -> Result<(String, String, Vec<u8>, i32), AppError> {
    let Template {
        name, format, q, ..
    } = template(id, account).await?;
    let today = crate::tenancy::today().await?;
    let slug: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let t = crate::actions::odata::run_all(&q, account).await?.table;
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
    let built = match async {
        let author = authorize_run(&queued).await?;
        build(queued.export_template_id, author).await
    }
    .await
    {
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
pub(crate) async fn done_file(
    tenant: Uuid,
    filter: Condition,
) -> Result<(String, String, Vec<u8>), AppError> {
    let run = Run::query()
        .filter(filter & Run::status.eq("done"))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    authorize_run(&run).await?;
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
            // SQL: i destinatari sono un array jsonb; `for update skip locked`
            type Scheduled = (Uuid, String, crate::sql::Jsonb<Vec<String>>, String, Option<Uuid>);
            let due: Vec<Scheduled> = crate::sql::query(
                "select id, name, recipients, origin, created_by_account_id from export_template
                 where schedule_day = $1 and (last_sent_on is null or last_sent_on < $2)
                 for update skip locked",
            )
            .bind(today.day() as i16)
            .bind(today).all()
            .await?;
            for (id, name, recipients, origin, author) in due {
                let Some(author) = author else { continue };
                crate::tenancy::act_as(author,None).await?;
                let authorization_hash = match authorization(id,author).await {
                    Ok(hash) => hash,
                    Err(AppError::Forbidden(_)) => continue,
                    Err(e) => return Err(e),
                };
                let (file_name, kind, data, rows) = build(id, author).await?;
                let path = crate::files::put(tenant, "esportazioni", &data).await?;
                let token = new_token();
                create!(Run {
                    export_template_id: id,
                    trigger: "schedule",
                    created_by_account_id: author,
                    authorization_hash,
                    status: "done",
                    rows,
                    file_name,
                    content_type: kind,
                    path,
                    token_hash: token_hash(&token),
                    expires_at: laravel::now().plus(7.days()),
                })
                .await?;
                for to in &recipients.0 {
                    enqueue_email(
                        NewEmail {
                            source: None,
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

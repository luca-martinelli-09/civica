//! Import guidato da Excel (piano F13): soci, rate aperte e beni in consegna da un file CSV o XLSX.
//! Il file si carica una volta; le sue colonne si abbinano ai campi (con un suggerimento dalle
//! intestazioni e gli abbinamenti salvati per nome); la prova a vuoto fa tutto in una transazione
//! che poi annulla, quindi il report di quadratura è quello dell'import vero: righe e totali del
//! file, righe con errore, righe e totali letti dal database. Le persone si riconoscono dal codice
//! fiscale (o da nome, cognome e data di nascita) e nascono se mancano. Ogni riga creata resta in
//! `import_row` con il riferimento esterno del file, così l'import si annulla entro `UNDO_DAYS`
//! giorni finché quelle righe non sono servite ad altro (un pagamento sulla rata, una ricevuta).

use crate::http::Query;
use crate::http::Valid;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use std::collections::HashMap;

use axum::body::Bytes;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use laravel::model::create;

use crate::actions::imports::{
    self, GuidedImportReport, ImportKind, UNDO_DAYS, guess, invalid, table,
};
use crate::actions::person_io::text;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{ImportPolicy, ImportRun as Upload};
use crate::pagination::{Page, PageQuery};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct UploadQuery {
    pub kind: ImportKind,
    pub file_name: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ImportField {
    pub code: String,
    pub required: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ImportUpload {
    pub id: Uuid,
    pub kind: ImportKind,
    pub headers: Vec<String>,
    /// Le prime righe del file, come testo.
    pub sample: Vec<Vec<String>>,
    pub rows: usize,
    /// Abbinamento suggerito: intestazione → campo.
    pub mapping: HashMap<String, String>,
    pub fields: Vec<ImportField>,
}

/// Carica il file da importare (CSV o XLSX, prima riga: intestazioni) e suggerisce l'abbinamento
/// delle colonne. Non importa nulla. Permesso `data.import`.
#[utoipa::path(post, path = "/imports", tag = "imports", params(UploadQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 201, body = ImportUpload), (status = 400, body = ErrorBody, description = "`import.unreadable`")))]
pub async fn store(
    current: CurrentAccount,
    Query(q): Query<UploadQuery>,
    body: Bytes,
) -> laravel::Result<Created<ImportUpload>> {
    // il permesso prima di leggere il file: leggerlo costa
    current.authorize(ImportPolicy::import, ()).await?;
    let (headers, data) = table(&body)?;
    let path = crate::files::put(current.tenant.id, "import", &body).await?;
    let id = create!(Upload {
        kind: q.kind.code(),
        file_name: q.file_name.trim(),
        path,
        created_by_account_id: current.id,
    })
    .await?
    .id;
    let mut mapping = HashMap::new();
    for h in &headers {
        if let Some(f) = guess(q.kind, h)
            && !mapping.values().any(|v| v == f)
        {
            mapping.insert(h.clone(), f.to_owned());
        }
    }
    Ok(Created(ImportUpload {
        id,
        kind: q.kind,
        sample: data
            .iter()
            .take(3)
            .map(|(_, r)| r.iter().map(|c| text(c).unwrap_or_default()).collect())
            .collect(),
        rows: data.len(),
        headers,
        mapping,
        fields: q
            .kind
            .all_fields()
            .map(|(code, required)| ImportField {
                code: code.to_owned(),
                required,
            })
            .collect(),
    }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ImportRunInput {
    /// Intestazione del file → campo.
    pub mapping: HashMap<String, String>,
    /// `true`: prova a vuoto, non resta nulla.
    #[serde(default)]
    pub dry_run: bool,
}

/// Prova a vuoto o import vero con l'abbinamento dato: il report di quadratura. La prova fa
/// le stesse scritture dell'import e poi le annulla. Permesso `data.import`.
#[utoipa::path(post, path = "/imports/{import}/run", tag = "imports", params(("import" = Uuid, Path)),
    request_body = ImportRunInput, security(("session" = [])),
    responses((status = 200, body = GuidedImportReport),
              (status = 400, body = ErrorBody, description = "`import.invalid` (abbinamento)"),
              (status = 409, body = ErrorBody, description = "`import.invalid`: già importato")))]
pub async fn run(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(input): Valid<ImportRunInput>,
) -> laravel::Result<Json<GuidedImportReport>> {
    current.authorize(ImportPolicy::import, ()).await?;
    let Upload {
        kind, status, path, ..
    } = Upload::query()
        .filter(Upload::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let data = crate::files::get(current.tenant.id, "import", &path).await?;
    if status != "ready" {
        return Err(invalid("file già importato").into());
    }
    let kind = ImportKind::parse(&kind).ok_or(AppError::NotFound)?;
    let report = imports::run(
        imports::Job {
            id,
            kind,
            account: current.id,
            locale: &current.tenant.default_locale,
            mapping: &input.mapping,
            dry_run: input.dry_run,
        },
        &data,
    )
    .await?;
    Ok(Json(report))
}

/// Annulla un import entro `UNDO_DAYS` giorni: cancella le righe create, dall'ultima. Se una è
/// servita ad altro (un pagamento sulla rata, un'iscrizione della persona) non tocca nulla.
/// Permesso `data.import`.
#[utoipa::path(post, path = "/imports/{import}/undo", tag = "imports", params(("import" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 409, body = ErrorBody, description = "`import.undo_blocked`")))]
pub async fn undo(current: CurrentAccount, Params(id): Params<Uuid>) -> laravel::Result<NoContent> {
    current.authorize(ImportPolicy::import, ()).await?;
    imports::undo(id).await?;
    Ok(NoContent)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ImportRunSummary {
    pub id: Uuid,
    pub kind: String,
    pub file_name: String,
    /// `ready`, `done`, `undone`.
    pub status: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub imported_at: Option<DateTime<Utc>>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub undone_at: Option<DateTime<Utc>>,
    /// Fino a quando si annulla.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub undo_until: Option<DateTime<Utc>>,
    #[schema(value_type = Option<GuidedImportReport>)]
    pub report: Option<Value>,
}

#[derive(sqlx::FromRow)]
struct CountedRun {
    #[sqlx(flatten)]
    run: ImportRunSummary,
    total: i64,
}

/// Gli import dell'ente, dai più recenti, a pagine. Permesso `data.import`.
#[utoipa::path(get, path = "/imports", tag = "imports", params(PageQuery), security(("session" = [])),
    responses((status = 200, body = Page<ImportRunSummary>)))]
pub async fn index(
    current: CurrentAccount,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Page<ImportRunSummary>>> {
    current.authorize(ImportPolicy::import, ()).await?;
    // SQL: la scadenza dell'annullo con `make_interval`, date del contratto, conteggio a finestra
    let (rows, total) = page
    .fetch(
        |limit, offset| {
    crate::sql::query(
        "select id, kind, file_name, status, created_at, imported_at, undone_at,
                case when status = 'done' then imported_at + make_interval(days => $1) end as undo_until, report,
                count(*) over () as total
         from import_run where status <> 'ready' or report is not null
         order by created_at desc, id limit $2 offset $3",
    )
    .bind(UNDO_DAYS as i32)
    .bind(limit)
    .bind(offset)
        },
        |r: &CountedRun| r.total,
    )
    .await?;
    Ok(Json(
        page.wrap(rows.into_iter().map(|r| r.run).collect(), total),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intestazioni_per_tipo() {
        assert_eq!(guess(ImportKind::Installments, "Importo €"), None);
        assert_eq!(guess(ImportKind::Installments, "Importo"), Some("amount"));
        assert_eq!(guess(ImportKind::Members, "Importo"), None);
        assert_eq!(
            guess(ImportKind::Members, "Numero socio"),
            Some("member_number")
        );
        assert_eq!(guess(ImportKind::Loans, "Codice fiscale"), Some("tax_code"));
        assert_eq!(guess(ImportKind::Loans, "Strumento"), Some("asset"));
    }
}

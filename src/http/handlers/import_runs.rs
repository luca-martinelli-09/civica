//! Le esecuzioni di un import: la prova a vuoto o l'import vero con l'abbinamento delle colonne.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use std::collections::HashMap;
use uuid::Uuid;

use crate::actions::imports::{self, GuidedImportReport, ImportKind, invalid};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{ImportPolicy, ImportRun as Upload};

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
#[utoipa::path(post, path = "/imports/{import}/runs", tag = "imports", params(("import" = Uuid, Path)),
    request_body = ImportRunInput, security(("session" = [])),
    responses((status = 200, body = GuidedImportReport),
              (status = 400, body = ErrorBody, description = "`import.invalid` (abbinamento)"),
              (status = 409, body = ErrorBody, description = "`import.invalid`: già importato")))]
pub async fn store(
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

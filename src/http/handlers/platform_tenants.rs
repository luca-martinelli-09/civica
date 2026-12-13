//! Gli enti della piattaforma visti dalla console: elenco, scheda, creazione col primo
//! amministratore invitato, nome e stato. Archiviazione ed eliminazione in `platform_tenant_archives`.

use crate::http::Query;
use crate::http::Valid;
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Inject, Params};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::console::record;
use crate::actions::signups;
use crate::auth::Operator;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::operator_actions::OperatorAction;
use crate::pagination::{Page, PageQuery};

pub use crate::actions::data::platform_tenants::{PlatformTenant, TenantAdmin, find};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TenantQuery {
    /// Cerca nel nome o nell'indirizzo dell'ente.
    #[param(nullable)]
    pub q: Option<String>,
    /// `active`, `inactive`, `archived`.
    #[param(nullable)]
    pub status: Option<String>,
    /// `created_at` (predefinito, decrescente) o `name`, con `-` davanti per il decrescente.
    #[param(nullable)]
    pub sort: Option<String>,
}

const STATUSES: &[&str] = &["active", "inactive", "archived"];

/// Gli enti della piattaforma, a pagine, dai più recenti.
#[utoipa::path(get, path = "/platform/tenants", tag = "platform", params(TenantQuery, PageQuery),
    responses((status = 200, body = Page<PlatformTenant>), (status = 401, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro o un ordine che non si legge")))]
pub async fn index(
    _operator: Operator,
    Query(q): Query<TenantQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Page<PlatformTenant>>> {
    crate::actions::ledger::one_of(q.status.as_deref(), STATUSES)?;
    let order = match q.sort.as_deref().unwrap_or("-created_at") {
        "name" => "lower(t.name), t.id",
        "-name" => "lower(t.name) desc, t.id",
        "created_at" => "t.created_at, t.id",
        "-created_at" => "t.created_at desc, t.id",
        _ => return Err(AppError::RequestInvalid("ordine".into()).into()),
    };
    let (rows, total) = crate::actions::data::platform_tenants::page(
        &page,
        q.status.as_deref().filter(|s| !s.is_empty()),
        q.q.as_deref(),
        order,
    )
    .await?;
    Ok(Json(page.wrap(rows, total)))
}

/// La scheda di un ente nella console.
#[derive(Serialize, utoipa::ToSchema)]
pub struct TenantDetail {
    #[serde(flatten)]
    pub tenant: PlatformTenant,
    pub dpa_version: Option<String>,
    pub legal_name: Option<String>,
    pub legal_form: Option<String>,
    pub tax_code: Option<String>,
    pub persons: i64,
    /// Gli account attivi.
    pub accounts: i64,
    pub admins: Vec<TenantAdmin>,
    pub exported_at: Option<DateTime<Utc>>,
    pub export_downloaded_at: Option<DateTime<Utc>>,
    /// Le ultime azioni degli operatori sull'ente (stato, archiviazione…), dalle più recenti.
    pub actions: Vec<OperatorAction>,
}

/// La scheda dell'ente: dati, numeri, amministratori e le azioni degli operatori.
#[utoipa::path(get, path = "/platform/tenants/{tenant}", tag = "platform", params(("tenant" = Uuid, Path)),
    responses((status = 200, body = TenantDetail), (status = 404, body = ErrorBody)))]
pub async fn show(
    _operator: Operator,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<TenantDetail>> {
    let tenant = find(id).await?;
    let (dpa_version, exported_at, downloaded_at) =
        crate::actions::data::platform_tenants::platform_row(id).await?;
    // i dati dell'ente si leggono nell'ente, con la RLS
    let (legal, persons, accounts, admins) = crate::tenancy::run(id, async || {
        crate::actions::data::platform_tenants::figures().await
    })
    .await?;
    let actions = crate::actions::data::operator_actions::recent(("tenant", id), 20).await?;
    let (legal_name, legal_form, tax_code) = match legal {
        Some((n, f, t)) => (Some(n), Some(f), t),
        None => (None, None, None),
    };
    Ok(Json(TenantDetail {
        tenant,
        dpa_version,
        legal_name,
        legal_form,
        tax_code,
        persons,
        accounts,
        admins,
        exported_at: exported_at.map(crate::support::time::to_utc),
        export_downloaded_at: downloaded_at.map(crate::support::time::to_utc),
        actions,
    }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NewTenantInput {
    pub name: String,
    /// L'indirizzo: `<slug>.<dominio della piattaforma>`; non si cambia più.
    pub slug: String,
    /// `asd`, `ssd`, `aps`, `odv`, `ets`, `other`.
    pub legal_form: String,
    /// Codice fiscale dell'entità giuridica (11 cifre).
    pub tax_code: String,
    /// Il primo amministratore, che riceve l'invito per scegliere la password.
    pub first_name: String,
    pub last_name: String,
    pub email: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CreatedTenant {
    pub id: Uuid,
}

/// Crea un ente col suo primo amministratore, che riceve l'invito dell'ente (link di 7 giorni).
#[utoipa::path(post, path = "/platform/tenants", tag = "platform", request_body = NewTenantInput,
    responses((status = 201, body = CreatedTenant),
              (status = 400, body = ErrorBody, description = "`signup.invalid`"),
              (status = 409, body = ErrorBody, description = "`signup.slug_taken`")))]
pub async fn store(
    state: Inject<AppState>,
    operator: Operator,
    headers: HeaderMap,
    Valid(t): Valid<NewTenantInput>,
) -> laravel::Result<Created<CreatedTenant>> {
    let new = signups::NewTenant {
        name: &t.name,
        slug: &t.slug,
        legal_form: &t.legal_form,
        tax_code: &t.tax_code,
        first_name: &t.first_name,
        last_name: &t.last_name,
        email: &t.email,
    };
    let (slug, email) = signups::check(&new)?;
    // l'ente nasce tutto o niente, invito compreso
    let id = crate::sql::savepoint(async || -> Result<Uuid, AppError> {
        let (id, _, account) = signups::create(&new, &slug, &email, None, None).await?;
        let tenant = crate::tenancy::by_id(id).await?.ok_or(AppError::NotFound)?;
        let origin = crate::http::handlers::access_recoveries::origin(&state, &headers, &slug);
        crate::actions::accounts::issue(
            &tenant,
            account,
            crate::actions::accounts::Purpose::Invite,
            &origin,
        )
        .await?;
        record(
            &operator,
            "tenant.create",
            Some(("tenant", id)),
            json!({ "slug": slug, "name": t.name.trim(), "admin": email }),
        )
        .await?;
        Ok(id)
    })
    .await?;
    Ok(Created(CreatedTenant { id }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TenantUpdate {
    /// Il nome dell'ente, come lo vedono le famiglie.
    pub name: String,
}

/// Cambia il nome dell'ente (l'indirizzo resta: è il dominio di accesso e delle passkey).
#[utoipa::path(put, path = "/platform/tenants/{tenant}", tag = "platform", params(("tenant" = Uuid, Path)),
    request_body = TenantUpdate,
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    operator: Operator,
    Params(id): Params<Uuid>,
    Valid(t): Valid<TenantUpdate>,
) -> laravel::Result<NoContent> {
    let name = t.name.trim();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(AppError::ConsoleInvalid("nome".into()).into());
    }
    let before = find(id).await?;
    crate::actions::data::platform_tenants::rename(id, name).await?;
    record(
        &operator,
        "tenant.update",
        Some(("tenant", id)),
        json!({ "before": before.name, "after": name }),
    )
    .await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct TenantStatusInput {
    /// `active` o `inactive` (sola lettura).
    pub status: String,
}

/// Attiva o disattiva un ente: disattivo, resta consultabile in sola lettura. Non un archiviato,
/// che prima si ripristina.
#[utoipa::path(post, path = "/platform/tenants/{tenant}/status", tag = "platform", params(("tenant" = Uuid, Path)),
    request_body = TenantStatusInput, responses((status = 204), (status = 400, body = ErrorBody),
              (status = 409, body = ErrorBody, description = "`console.archived`")))]
pub async fn update_status(
    operator: Operator,
    Params(id): Params<Uuid>,
    Valid(s): Valid<TenantStatusInput>,
) -> laravel::Result<NoContent> {
    if !["active", "inactive"].contains(&s.status.as_str()) {
        return Err(AppError::ConsoleInvalid("stato".into()).into());
    }
    let tenant = find(id).await?;
    if tenant.status == "archived" {
        return Err(AppError::ConsoleArchived.into());
    }
    crate::actions::data::platform_tenants::set_status(id, &s.status).await?;
    record(
        &operator,
        "tenant.status",
        Some(("tenant", id)),
        json!({ "before": tenant.status, "after": s.status }),
    )
    .await?;
    Ok(NoContent)
}

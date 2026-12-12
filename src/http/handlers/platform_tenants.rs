//! Gli enti della piattaforma visti dalla console: elenco, scheda, creazione col primo
//! amministratore invitato, nome e stato. Archiviazione ed eliminazione in `platform_tenant_archives`.

use crate::http::Query;
use crate::http::Valid;
use axum::http::HeaderMap;
use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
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
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PlatformTenant {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    /// `active`, `inactive` (sola lettura) o `archived` (non si apre più).
    pub status: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub archived_at: Option<DateTime<Utc>>,
    /// Archiviato da più di 30 giorni: non si ripristina più, si elimina.
    pub archive_expired: bool,
}

// i 30 giorni sono `console::ARCHIVE_DAYS`
const COLUMNS: &str = "t.id, t.slug, t.name, t.status, t.created_at, t.archived_at,
    coalesce(t.archived_at < (now() at time zone 'utc') - make_interval(days => 30), false) as archive_expired";

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: PlatformTenant,
    total: i64,
}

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
    // SQL: ricerca e stato facoltativi, conteggio a finestra, date chrono del contratto
    let (rows, total) = page
        .fetch(
            |limit, offset| {
                crate::sql::query_built(&format!(
                    "select {COLUMNS}, count(*) over () as total
                     from platform.tenant t
                     where ($1::text is null or t.status = $1)
                       and concat_ws(' ', t.slug, t.name) ilike all($2::text[])
                     order by {order} limit $3 offset $4"
                ))
                .bind(q.status.as_deref().filter(|s| !s.is_empty()))
                .bind(crate::actions::persons::search_words(q.q.as_deref()))
                .bind(limit)
                .bind(offset)
            },
            |r: &Counted| r.total,
        )
        .await?;
    Ok(Json(
        page.wrap(rows.into_iter().map(|c| c.row).collect(), total),
    ))
}

/// Un amministratore dell'ente (ruolo di sistema).
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TenantAdmin {
    pub name: String,
    pub email: String,
    /// `invited`, `active`, `disabled`.
    pub status: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub last_login_at: Option<DateTime<Utc>>,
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

/// L'ente, se c'è.
pub(crate) async fn find(id: Uuid) -> Result<PlatformTenant, AppError> {
    // SQL: le colonne calcolate dell'elenco
    crate::sql::query_built(&format!(
        "select {COLUMNS} from platform.tenant t where t.id = $1"
    ))
    .bind(id)
    .optional::<PlatformTenant>()
    .await?
    .ok_or(AppError::NotFound)
}

/// La scheda dell'ente: dati, numeri, amministratori e le azioni degli operatori.
#[utoipa::path(get, path = "/platform/tenants/{tenant}", tag = "platform", params(("tenant" = Uuid, Path)),
    responses((status = 200, body = TenantDetail), (status = 404, body = ErrorBody)))]
pub async fn show(
    _operator: Operator,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<TenantDetail>> {
    let tenant = find(id).await?;
    type Platform = (
        Option<String>,
        Option<laravel::time::Timestamp>,
        Option<laravel::time::Timestamp>,
    );
    let (dpa_version, exported_at, downloaded_at): Platform = db::table("platform.tenant")
        .select(["dpa_version", "exported_at", "export_downloaded_at"])
        .filter(col("id").eq(id))
        .sole()
        .await?;
    // i dati dell'ente si leggono nell'ente, con la RLS
    let (legal, persons, accounts, admins) = crate::tenancy::run(id, async || {
        // SQL: l'entità principale, i conteggi e gli amministratori col ruolo di sistema
        let legal: Option<(String, String, Option<String>)> = crate::sql::query(
            "select name, legal_form, tax_code from legal_entity
             order by code = 'principale' desc, name limit 1",
        )
        .optional()
        .await?;
        let persons: i64 = crate::sql::query("select count(*) from person")
            .scalar_one()
            .await?;
        let accounts: i64 =
            crate::sql::query("select count(*) from account where status = 'active'")
                .scalar_one()
                .await?;
        let admins: Vec<TenantAdmin> = crate::sql::query(
            "select distinct concat_ws(' ', p.first_name, p.last_name) as name, a.email, a.status,
                    a.last_login_at
             from account a
             join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
             join role_assignment ra on ra.tenant_id = a.tenant_id and ra.account_id = a.id
                                    and ra.valid_to is null
             join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id and r.is_system
                         and r.key = 'admin'
             order by a.email",
        )
        .all()
        .await?;
        Ok::<_, laravel::Error>((legal, persons, accounts, admins))
    })
    .await?;
    let actions = crate::http::handlers::operator_actions::recent(("tenant", id), 20).await?;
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
    db::table("platform.tenant")
        .filter(col("id").eq(id))
        .update(values! { name: name })
        .await?;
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
    db::table("platform.tenant")
        .filter(col("id").eq(id) & col("status").ne("archived"))
        .update(values! { status: &s.status })
        .await?;
    record(
        &operator,
        "tenant.status",
        Some(("tenant", id)),
        json!({ "before": tenant.status, "after": s.status }),
    )
    .await?;
    Ok(NoContent)
}

#[cfg(test)]
mod tests {
    #[test]
    fn i_giorni_della_query_sono_quelli_della_costante() {
        let days = format!("days => {}", crate::actions::console::ARCHIVE_DAYS);
        assert!(super::COLUMNS.contains(&days), "vanno cambiati insieme");
    }
}

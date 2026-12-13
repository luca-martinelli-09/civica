//! Le query di `http::handlers::platform_tenants`.

use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use serde::Serialize;
use uuid::Uuid;

use crate::error::AppError;
use crate::pagination::PageQuery;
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

/// Una pagina degli enti con lo stato dato, che rispondono alla ricerca, nell'ordine dato (un
/// frammento fisso del codice), col numero di tutti.
pub async fn page(
    page: &PageQuery,
    status: Option<&str>,
    search: Option<&str>,
    order: &str,
) -> laravel::Result<(Vec<PlatformTenant>, i64)> {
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
                .bind(status)
                .bind(crate::actions::persons::search_words(search))
                .bind(limit)
                .bind(offset)
            },
            |r: &Counted| r.total,
        )
        .await?;
    Ok((rows.into_iter().map(|c| c.row).collect(), total))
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

/// L'ente, se c'è.
pub async fn find(id: Uuid) -> Result<PlatformTenant, AppError> {
    // SQL: le colonne calcolate dell'elenco
    crate::sql::query_built(&format!(
        "select {COLUMNS} from platform.tenant t where t.id = $1"
    ))
    .bind(id)
    .optional::<PlatformTenant>()
    .await?
    .ok_or(AppError::NotFound)
}

/// Versione dell'accordo e istanti dell'esportazione dell'ente.
pub async fn platform_row(
    id: Uuid,
) -> laravel::Result<(
    Option<String>,
    Option<laravel::time::Timestamp>,
    Option<laravel::time::Timestamp>,
)> {
    db::table("platform.tenant")
        .select(["dpa_version", "exported_at", "export_downloaded_at"])
        .filter(col("id").eq(id))
        .sole()
        .await
}

/// Nell'ente: l'entità principale (nome, forma, codice fiscale), le persone, gli account attivi e
/// gli amministratori col ruolo di sistema.
#[allow(clippy::type_complexity)]
pub async fn figures() -> laravel::Result<(
    Option<(String, String, Option<String>)>,
    i64,
    i64,
    Vec<TenantAdmin>,
)> {
    // SQL: l'entità principale, i conteggi e gli amministratori col ruolo di sistema
    let legal: Option<(String, String, Option<String>)> = crate::sql::query(
        "select name, legal_form, tax_code from legal_entity
         order by code = 'principale' desc, name limit 1",
    )
    .optional()
    .await?;
    let persons = db::table("person").count().await? as i64;
    let accounts = db::table("account")
        .filter(col("status").eq("active"))
        .count()
        .await? as i64;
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
    Ok((legal, persons, accounts, admins))
}

/// Cambia il nome dell'ente.
pub async fn rename(id: Uuid, name: &str) -> laravel::Result<()> {
    db::table("platform.tenant")
        .filter(col("id").eq(id))
        .update(values! { name: name })
        .await?;
    Ok(())
}

/// Cambia lo stato dell'ente, se non è archiviato.
pub async fn set_status(id: Uuid, status: &str) -> laravel::Result<()> {
    db::table("platform.tenant")
        .filter(col("id").eq(id) & col("status").ne("archived"))
        .update(values! { status: status })
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn i_giorni_della_query_sono_quelli_della_costante() {
        let days = format!("days => {}", crate::actions::console::ARCHIVE_DAYS);
        assert!(super::COLUMNS.contains(&days), "vanno cambiati insieme");
    }
}

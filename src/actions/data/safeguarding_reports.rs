//! Le query di `http::handlers::safeguarding_reports`.

use chrono::{DateTime, Utc};
use laravel::db::{self, values};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Report {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub legal_entity_name: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub submitted_at: DateTime<Utc>,
    /// Null se anonima.
    pub reporter_name: Option<String>,
    /// `received`, `in_progress`, `closed`.
    pub status: String,
    pub handled_by_name: Option<String>,
}

/// Le segnalazioni che legge chi accede: quelle delle entità di cui è il responsabile in carica.
// SQL (con `MINE`): il filtro del responsabile in carica in `join`, i nomi, il contratto in chrono
const MINE: &str = "select r.id, r.legal_entity_id, e.name as legal_entity_name, r.submitted_at,
        rp.first_name || ' ' || rp.last_name as reporter_name, r.status,
        hp.first_name || ' ' || hp.last_name as handled_by_name
     from safeguarding_report r
     join legal_entity e on e.tenant_id = r.tenant_id and e.id = r.legal_entity_id
     join safeguarding_officer o on o.tenant_id = r.tenant_id and o.legal_entity_id = r.legal_entity_id
          and o.valid_to is null and o.person_id = $1
     left join person rp on rp.tenant_id = r.tenant_id and rp.id = r.reporter_person_id
     left join person hp on hp.tenant_id = r.tenant_id and hp.id = r.handled_by_person_id";

/// Le segnalazioni delle entità di cui la persona è il responsabile in carica, prima le aperte.
pub async fn list(person: Uuid) -> laravel::Result<Vec<Report>> {
    // SQL: `MINE`, vedi sopra
    crate::sql::query_built(&format!(
        "{MINE} order by r.status = 'closed', r.submitted_at desc"
    ))
    .bind(person)
    .all()
    .await
}

/// La segnalazione, se la persona è il responsabile in carica della sua entità.
pub async fn find(person: Uuid, id: Uuid) -> laravel::Result<Option<Report>> {
    // SQL: `MINE`, vedi sopra
    crate::sql::query_built(&format!("{MINE} where r.id = $2"))
        .bind(person)
        .bind(id)
        .optional()
        .await
}

/// La lettura della segnalazione nell'audit.
pub async fn audit_read(account: Uuid, report: Uuid) -> laravel::Result<()> {
    db::table("audit_log")
        .insert(values! {
            account_id: account,
            action: "read",
            entity: "safeguarding_report",
            entity_id: report,
        })
        .await?;
    Ok(())
}

/// Il cambio di stato della segnalazione nell'audit.
pub async fn audit_status(account: Uuid, report: Uuid, status: &str) -> laravel::Result<()> {
    db::table("audit_log")
        .insert(values! {
            account_id: account,
            action: "update",
            entity: "safeguarding_report",
            entity_id: report,
            after: json!({"status": status}),
        })
        .await?;
    Ok(())
}

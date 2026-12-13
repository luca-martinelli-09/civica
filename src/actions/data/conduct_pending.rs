//! Le query di `http::handlers::conduct_pending`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::safeguarding::{ACCEPTED, REQUIRED};
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PendingConduct {
    pub person_id: Uuid,
    pub person_name: String,
    /// `member` e/o `staff`.
    pub reasons: Vec<String>,
    /// L'ultima accettazione, di una versione precedente o scaduta.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub last_accepted_at: Option<DateTime<Utc>>,
}

/// Chi deve accettare il codice `code_id` dell'ente giuridico e non l'ha fatto.
pub async fn pending(legal_entity_id: Uuid, code_id: Uuid) -> laravel::Result<Vec<PendingConduct>> {
    // SQL: chi deve accettare (`REQUIRED`, `union all` con `array_agg`) e chi non l'ha fatto
    crate::sql::query_built(&format!(
        "select r.person_id, p.first_name || ' ' || p.last_name as person_name, r.reasons,
                (select max(a.accepted_at) from conduct_acceptance a join conduct_code c on c.tenant_id = a.tenant_id and c.id = a.conduct_code_id
                 where a.person_id = r.person_id and c.legal_entity_id = $1) as last_accepted_at
         from ({REQUIRED}) r join person p on p.tenant_id = app_tenant() and p.id = r.person_id
         where p.deleted_at is null and not {ACCEPTED}
         order by p.last_name, p.first_name"
    ))
    .bind(legal_entity_id)
    .bind(code_id)
    .all()
    .await
}

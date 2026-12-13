//! Le query di `http::handlers::space_occupations`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Occupation {
    pub source: String,
    pub source_id: Uuid,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub starts_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub ends_at: DateTime<Utc>,
    /// Lo spazio richiesto: diverso da questo se l'occupazione viene da uno spazio che lo contiene.
    pub origin_space_id: Uuid,
    pub origin_space_name: String,
    /// Il motivo, per le chiusure.
    pub label: Option<String>,
}

/// Le occupazioni degli spazi `spaces` che toccano l'intervallo, per inizio.
pub async fn list(
    spaces: &[Uuid],
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    locale: &str,
) -> laravel::Result<Vec<Occupation>> {
    // una sola riga per occupazione: quella della palestra intera c'è su ognuna delle sue metà
    // SQL: `distinct on`, intervalli `tsrange` e nome dai jsonb i18n
    crate::sql::query(
        "select * from (
           select distinct on (o.source, o.source_id, o.starts_at, o.ends_at) o.source, o.source_id, o.starts_at,
                  o.ends_at, o.origin_space_id,
                  coalesce(s.name_i18n ->> $4, s.name_i18n ->> 'it') as origin_space_name,
                  (select c.reason from space_closure c where o.source = 'closure' and c.id = o.source_id) as label
           from space_occupation o join space s on s.tenant_id = o.tenant_id and s.id = o.origin_space_id
           where o.space_id = any($1)
             and tsrange(o.starts_at, o.ends_at) && tsrange($2::timestamptz at time zone 'UTC', $3::timestamptz at time zone 'UTC')
           order by o.source, o.source_id, o.starts_at, o.ends_at) x
         order by starts_at, origin_space_name",
    )
    .bind(spaces)
    .bind(from)
    .bind(to)
    .bind(locale)
    .all()
    .await
}

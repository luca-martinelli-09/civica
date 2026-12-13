//! Le query di `http::handlers::insurance_policies`.

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct InsurancePolicy {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub insurer: String,
    pub number: String,
    #[sqlx(json)]
    pub covers: Vec<String>,
    pub valid_from: NaiveDate,
    pub valid_to: NaiveDate,
    pub note: Option<String>,
    /// Scade entro 30 giorni o è scaduta.
    pub expiring: bool,
}

/// Le polizze dell'ente, dalla scadenza più lontana.
pub async fn list() -> laravel::Result<Vec<InsurancePolicy>> {
    // SQL: `covers` è un jsonb, che i modelli non hanno
    crate::sql::query(
        "select id, legal_entity_id, insurer, number, covers, valid_from, valid_to, note,
                valid_to < (now() at time zone 'Europe/Rome')::date + 30 as expiring
         from insurance_policy order by valid_to desc",
    )
    .all()
    .await
}

/// Registra una polizza e ne restituisce l'id.
pub async fn insert(
    legal_entity_id: Uuid,
    insurer: &str,
    number: &str,
    covers: serde_json::Value,
    valid_from: NaiveDate,
    valid_to: NaiveDate,
    note: Option<&str>,
) -> laravel::Result<Uuid> {
    // SQL: `covers` è un jsonb, che i modelli e il query builder non scrivono
    crate::sql::query(
        "insert into insurance_policy (legal_entity_id, insurer, number, covers, valid_from, valid_to, note)
         values ($1, $2, $3, $4, $5, $6, $7) returning id",
    )
    .bind(legal_entity_id)
    .bind(insurer)
    .bind(number)
    .bind(covers)
    .bind(valid_from)
    .bind(valid_to)
    .bind(note)
    .scalar_one()
    .await
}

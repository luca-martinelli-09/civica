//! Le query di `actions::statements`.

use serde_json::Value;
use uuid::Uuid;

use crate::sql::{Fetch as _, Jsonb};

/// Quale rendiconto: l'entità, il tipo e, secondo il tipo, l'anno o il centro di costo.
#[derive(Clone, Copy)]
pub struct Key {
    pub legal_entity_id: Uuid,
    pub kind: &'static str,
    pub year: Option<i16>,
    pub cost_center_id: Option<Uuid>,
}

/// I dati scritti a mano del rendiconto, se ce ne sono.
pub async fn load(key: Key) -> laravel::Result<Option<Value>> {
    // SQL: `is not distinct from` sulla chiave con i nulli
    crate::sql::query(
        "select data from financial_statement
         where legal_entity_id = $1 and kind = $2 and year is not distinct from $3
           and cost_center_id is not distinct from $4",
    )
    .bind(key.legal_entity_id)
    .bind(key.kind)
    .bind(key.year)
    .bind(key.cost_center_id)
    .scalar_optional()
    .await
}

pub async fn save(key: Key, data: &Value) -> laravel::Result<()> {
    // SQL: upsert sull'indice unico `nulls not distinct`
    crate::sql::query(
        "insert into financial_statement (legal_entity_id, kind, year, cost_center_id, data)
         values ($1, $2, $3, $4, $5)
         on conflict (tenant_id, legal_entity_id, kind, year, cost_center_id)
         do update set data = excluded.data, updated_at = (now() at time zone 'utc')",
    )
    .bind(key.legal_entity_id)
    .bind(key.kind)
    .bind(key.year)
    .bind(key.cost_center_id)
    .bind(data)
    .exec()
    .await?;
    Ok(())
}

/// I rendiconti salvati di un tipo: entità, anno e dati, dal più recente.
pub async fn saved(kind: &str) -> laravel::Result<Vec<(Uuid, Option<i16>, Jsonb<Value>)>> {
    // SQL: colonna `data` jsonb
    crate::sql::query(
        "select legal_entity_id, year, data from financial_statement where kind = $1
         order by year desc, legal_entity_id",
    )
    .bind(kind)
    .all()
    .await
}

pub async fn delete(key: Key) -> laravel::Result<u64> {
    // SQL: come `load`
    crate::sql::query(
        "delete from financial_statement
         where legal_entity_id = $1 and kind = $2 and year is not distinct from $3
           and cost_center_id is not distinct from $4",
    )
    .bind(key.legal_entity_id)
    .bind(key.kind)
    .bind(key.year)
    .bind(key.cost_center_id)
    .exec()
    .await
}

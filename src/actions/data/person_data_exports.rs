//! Le query di `http::handlers::person_data_exports`.

use serde_json::Value;
use uuid::Uuid;

use crate::sql::Fetch as _;

/// La scheda della persona come jsonb, senza le colonne escluse; `None` se non c'è.
pub async fn person(id: Uuid, skip: &[String]) -> laravel::Result<Option<Value>> {
    // SQL: la scheda come jsonb (`to_jsonb`) senza le colonne escluse
    crate::sql::query(
        "select to_jsonb(p) - $2::text[] - 'tenant_id' - 'custom_special_enc' from person p where p.id = $1",
    )
    .bind(id)
    .bind(skip).scalar_optional()
    .await
}

/// Le righe di `table` dove `column` nomina la persona, come jsonb senza le colonne escluse.
/// Tabella e colonna vengono dal catalogo del database, non dalla richiesta.
pub async fn related(
    table: &str,
    column: &str,
    id: Uuid,
    skip: &[String],
    viewer: Uuid,
) -> laravel::Result<Vec<Value>> {
    // SQL: ogni riga come jsonb (`to_jsonb`) senza le colonne escluse
    crate::sql::query_built(&format!(
        "select to_jsonb(r) - $2::text[] - 'tenant_id' from public.\"{table}\" r
         where r.\"{column}\" = $1 and {} and $3::uuid is not null",
        crate::actions::data::tenant_exports::visible(table, "$3")
    ))
    .bind(id)
    .bind(skip)
    .bind(viewer)
    .scalar_all()
    .await
}

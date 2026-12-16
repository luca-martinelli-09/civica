//! Le query di `http::handlers::consent_kinds`.

use laravel::db::{self, col};
use serde_json::Value;

use crate::sql::Fetch as _;

/// Aggiunge un tipo di consenso dell'ente.
pub async fn insert(code: &str, name_i18n: Value, required: bool) -> laravel::Result<u64> {
    // SQL: il nome in jsonb
    crate::sql::query("insert into consent_kind (code, name_i18n, required) values ($1, $2, $3)")
        .bind(code)
        .bind(name_i18n)
        .bind(required)
        .exec()
        .await
}

/// Modifica un tipo (per uno di sempre crea la sua riga alla prima modifica); dice quante righe ha
/// toccato.
pub async fn save(
    code: &str,
    builtin: bool,
    name_i18n: Option<Value>,
    required: bool,
    archived: bool,
) -> laravel::Result<u64> {
    // SQL: `on conflict` e l'archiviazione che tiene la data della prima volta
    let sql = if builtin {
        "insert into consent_kind (code, name_i18n, required, archived_at)
         values ($1, $2, $3, case when $4 then (now() at time zone 'utc') end)
         on conflict (tenant_id, code) do update set name_i18n = excluded.name_i18n,
             required = excluded.required,
             archived_at = case when $4 then coalesce(consent_kind.archived_at, excluded.archived_at) end"
    } else {
        "update consent_kind set name_i18n = $2, required = $3,
             archived_at = case when $4 then coalesce(archived_at, (now() at time zone 'utc')) end
         where code = $1"
    };
    crate::sql::query(sql)
        .bind(code)
        .bind(name_i18n)
        .bind(required)
        .bind(archived)
        .exec()
        .await
}

/// Se il tipo ha informative, anche in bozza.
pub async fn has_notices(code: &str) -> laravel::Result<bool> {
    db::table("notice")
        .filter(col("kind").eq(code))
        .exists()
        .await
}

/// Toglie un tipo dell'ente; dice quante righe ha tolto.
pub async fn delete(code: &str) -> laravel::Result<u64> {
    db::table("consent_kind")
        .filter(col("code").eq(code))
        .delete()
        .await
}

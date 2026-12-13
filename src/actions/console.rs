//! La console della piattaforma (`docs/console-struttura.md`): il registro delle azioni degli
//! operatori, il lucchetto delle modifiche agli operatori e l'eliminazione definitiva di un ente.

use laravel::db::{self, values};
use serde_json::Value;
use uuid::Uuid;

use crate::auth::Operator;
use crate::error::AppError;
use crate::sql::Fetch as _;

/// Giorni in cui un ente archiviato si può ripristinare.
pub const ARCHIVE_DAYS: i32 = 30;

/// Una riga del registro delle azioni degli operatori. `details` non porta mai segreti.
pub async fn record(
    operator: &Operator,
    action: &str,
    target: Option<(&str, Uuid)>,
    details: Value,
) -> laravel::Result<()> {
    record_as(operator.id, operator.ip.as_deref(), action, target, details).await
}

/// Come `record`, per chi non ha ancora una sessione completa (l'invitato che sceglie la password).
pub async fn record_as(
    operator_id: Uuid,
    ip: Option<&str>,
    action: &str,
    target: Option<(&str, Uuid)>,
    details: Value,
) -> laravel::Result<()> {
    db::table("platform.operator_action")
        .insert(values! {
            operator_id: operator_id,
            action: action,
            target_type: target.map(|t| t.0),
            target_id: target.map(|t| t.1),
            details: details,
            ip: ip,
        })
        .await?;
    Ok(())
}

/// Le modifiche agli operatori una alla volta, in una transazione: chi agisce è ancora attivo
/// quando la sua modifica si conferma, così resta sempre almeno un operatore attivo anche con due
/// operatori che si disattivano a vicenda nello stesso momento.
pub async fn locked<T>(
    operator: &Operator,
    work: impl AsyncFnOnce() -> Result<T, AppError>,
) -> Result<T, AppError> {
    crate::sql::savepoint(async || {
        // SQL: lucchetto della transazione, senza permessi sulla tabella
        crate::sql::query("select pg_advisory_xact_lock(hashtext('platform.operator'))")
            .exec()
            .await?;
        let active: bool = crate::sql::query(
            "select exists (select 1 from platform.operator where id = $1 and active)",
        )
        .bind(operator.id)
        .scalar_one()
        .await?;
        if !active {
            return Err(AppError::Unauthenticated);
        }
        work().await
    })
    .await
}

/// Elimina l'ente e tutte le sue righe, come il ripristino le toglie prima di reinserirle
/// (`backup::restore`), poi i suoi file. Restituisce le righe tolte.
pub async fn purge(tenant: Uuid) -> Result<i64, Box<dyn std::error::Error + Send + Sync>> {
    let mut owner = crate::sql::owner()?.begin().await?;
    let mut tx = owner.native().await?;
    sqlx::query("select set_config('app.tenant_id', $1, true)")
        .bind(tenant.to_string())
        .execute(&mut *tx)
        .await?;
    // solo questa sessione: trigger e chiavi esterne spenti (registro immutabile compreso)
    sqlx::query("set local session_replication_role = replica")
        .execute(&mut *tx)
        .await?;
    let tables: Vec<String> = sqlx::query_scalar(
        "select format('%I.%I', table_schema, table_name) from information_schema.columns c
         where table_schema in ('public', 'platform') and column_name = 'tenant_id'
           and exists (select 1 from information_schema.tables t where t.table_schema = c.table_schema
                       and t.table_name = c.table_name and t.table_type = 'BASE TABLE')",
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut removed = 0;
    for table in tables {
        removed += sqlx::query(sqlx::AssertSqlSafe(format!(
            "delete from {table} where tenant_id = $1"
        )))
        .bind(tenant)
        .execute(&mut *tx)
        .await?
        .rows_affected() as i64;
    }
    // le reti di cui l'ente era il capofila (le chiavi esterne sono spente)
    // SQL: sottoquery sulle reti, nella transazione del proprietario a RLS e trigger spenti
    sqlx::query(
        "delete from platform.network_member where network_id in
             (select id from platform.network where owner_tenant_id = $1)",
    )
    .bind(tenant)
    .execute(&mut *tx)
    .await?;
    sqlx::query("delete from platform.network where owner_tenant_id = $1")
        .bind(tenant)
        .execute(&mut *tx)
        .await?;
    sqlx::query("delete from platform.tenant where id = $1")
        .bind(tenant)
        .execute(&mut *tx)
        .await?;
    drop(tx);
    owner.commit().await?;
    match laravel::storage::delete_directory(&format!("enti/{tenant}")).await {
        Ok(()) => {}
        Err(e) if e.is::<laravel::storage::NotFound>() => {}
        Err(e) => return Err(e.to_string().into()),
    }
    Ok(removed)
}

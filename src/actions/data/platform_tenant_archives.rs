//! Le query di `http::handlers::platform_tenant_archives`.

use laravel::db::{self, col, values};
use uuid::Uuid;

/// Il file dell'esportazione sul disco, se c'è.
pub async fn export_path(id: Uuid) -> laravel::Result<Option<String>> {
    db::table("platform.tenant")
        .filter(col("id").eq(id))
        .value("export_path")
        .await
        .map(Option::flatten)
}

/// Archivia l'ente, se non lo è già: le righe cambiate.
pub async fn archive(id: Uuid) -> laravel::Result<u64> {
    db::table("platform.tenant")
        .filter(col("id").eq(id) & col("status").ne("archived"))
        .update(values! {
            status: "archived",
            archived_at: db::raw!("(now() at time zone 'utc')"),
        })
        .await
}

/// Riattiva l'ente archiviato, senza più l'esportazione.
pub async fn restore(id: Uuid) -> laravel::Result<u64> {
    db::table("platform.tenant")
        .filter(col("id").eq(id) & col("status").eq("archived"))
        .update(values! {
            status: "active",
            archived_at: None::<laravel::time::Timestamp>,
            export_path: None::<String>,
            exported_at: None::<laravel::time::Timestamp>,
            export_downloaded_at: None::<laravel::time::Timestamp>,
        })
        .await
}

/// Segna la nuova esportazione dell'ente, non ancora scaricata.
pub async fn set_export(id: Uuid, path: &str) -> laravel::Result<u64> {
    db::table("platform.tenant")
        .filter(col("id").eq(id))
        .update(values! {
            export_path: path,
            exported_at: db::raw!("(now() at time zone 'utc')"),
            export_downloaded_at: None::<laravel::time::Timestamp>,
        })
        .await
}

/// Segna l'esportazione dell'ente come scaricata.
pub async fn mark_downloaded(id: Uuid) -> laravel::Result<u64> {
    db::table("platform.tenant")
        .filter(col("id").eq(id))
        .update(values! { export_downloaded_at: db::raw!("(now() at time zone 'utc')") })
        .await
}

/// Il file dell'esportazione e quando è stata scaricata.
pub async fn export_state(
    id: Uuid,
) -> laravel::Result<(Option<String>, Option<laravel::time::Timestamp>)> {
    db::table("platform.tenant")
        .select(["export_path", "export_downloaded_at"])
        .filter(col("id").eq(id))
        .sole()
        .await
}

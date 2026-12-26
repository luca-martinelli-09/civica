//! Le query di `http::handlers::persons`.

use std::collections::HashMap;

use laravel::db::sqlx::AssertSqlSafe;
use laravel::db::{self, col};
use uuid::Uuid;

use crate::models;

/// Il semaforo dei documenti di ogni persona della pagina.
pub async fn document_lights(people: &[models::Person]) -> laravel::Result<HashMap<Uuid, String>> {
    let ids: Vec<Uuid> = people.iter().map(|p| p.id).collect();
    // SQL: il semaforo di `documents::light_of`, un'espressione SQL composta per persona
    let sql = format!(
        "select p.id, {} as light from person p where p.id = any($1)",
        crate::actions::documents::light_of("p.id")
    );
    let rows = db::default_connection_for::<db::sqlx::Postgres>()?
        .query(AssertSqlSafe(sql))
        .bind(ids)
        .select()
        .await?;
    let mut lights = HashMap::new();
    for row in rows {
        use db::sqlx::Row as _;
        if let Some(light) = row.try_get::<Option<String>, _>("light")? {
            lights.insert(row.try_get("id")?, light);
        }
    }
    Ok(lights)
}

/// Lo stato dell'account di accesso della persona, se ne ha uno.
pub async fn account_status(person: Uuid) -> laravel::Result<Option<String>> {
    db::table("account")
        .filter(col("person_id").eq(person))
        .value("status")
        .await
}

/// Se l'email (in minuscolo) è bloccata dalla piattaforma; lo si dice solo a un ente che le ha già
/// scritto, o direbbe se un indirizzo qualunque è in uso altrove.
pub async fn email_suppressed(email: &str) -> laravel::Result<bool> {
    db::table("platform.email_suppression")
        .filter(col("email").eq(email.to_lowercase()) & col("suppressed").eq(true))
        .filter(db::raw!(
            "exists (select 1 from message m where lower(m.recipient) = lower({email}))"
        ))
        .exists()
        .await
}

//! Dati di sviluppo: due enti con un account amministratore ciascuno. Mai in produzione.

use sqlx::PgPool;

use crate::auth::hash_password;

/// Crea (se mancano) l'ente `slug` e un account attivo. Va eseguito con la connessione del proprietario.
pub async fn tenant_with_account(
    owner: &PgPool,
    slug: &str,
    email: &str,
    password: &str,
) -> Result<uuid::Uuid, sqlx::Error> {
    let mut tx = owner.begin().await?;
    let tenant_id: uuid::Uuid = sqlx::query_scalar(
        "insert into platform.tenant (slug, name) values ($1, $1)
         on conflict (slug) do update set slug = excluded.slug
         returning id",
    )
    .bind(slug)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "select set_config('app.tenant_id', $1, true), set_config('timezone', 'Europe/Rome', true)",
    )
    .bind(tenant_id.to_string())
    .execute(&mut *tx)
    .await?;

    let exists: bool =
        sqlx::query_scalar("select exists (select 1 from account where lower(email) = lower($1))")
            .bind(email)
            .fetch_one(&mut *tx)
            .await?;
    if !exists {
        let person_id: uuid::Uuid = sqlx::query_scalar(
            "insert into person (first_name, last_name, email) values ('Admin', $1, $2) returning id",
        )
        .bind(slug)
        .bind(email)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "insert into account (person_id, email, password_hash, status, email_verified_at)
             values ($1, $2, $3, 'active', now())",
        )
        .bind(person_id)
        .bind(email)
        .bind(
            hash_password(password)
                .await
                .map_err(|e| sqlx::Error::Protocol(e.to_string()))?,
        )
        .execute(&mut *tx)
        .await?;
    }
    // ruolo di sistema con tutti i permessi, assegnato all'account
    sqlx::query(
        "insert into role (key, name_i18n, is_system) values ('admin', '{\"it\": \"Amministratore\", \"en\": \"Administrator\"}', true)
         on conflict (tenant_id, key) do nothing",
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "insert into role_assignment (account_id, role_id)
         select a.id, r.id from account a, role r
         where lower(a.email) = lower($1) and r.key = 'admin'
           and not exists (select 1 from role_assignment ra where ra.account_id = a.id and ra.role_id = r.id)",
    )
    .bind(email)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(tenant_id)
}

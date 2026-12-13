//! Dati di sviluppo: enti con un account amministratore ciascuno. Mai in produzione. Li usano i
//! seeder (`database/seeders`) e i test.

use uuid::Uuid;

use crate::auth::hash_password;
use crate::sql::{self, Fetch as _};
use crate::tenancy;

/// `tenancy::run` sulla connessione dell'applicazione (`app_user`, RLS), anche quando la
/// predefinita è un'altra (`db:seed … --database owner`).
pub async fn in_tenant<T>(
    tenant: Uuid,
    work: impl AsyncFnOnce() -> laravel::Result<T>,
) -> laravel::Result<T> {
    let app = laravel::config().database.default.clone();
    laravel::db::using_connection(app, tenancy::run(tenant, work)).await
}

/// Crea (se mancano) l'ente `slug` e un account attivo amministratore. Si può rieseguire: la
/// seconda volta non aggiunge nulla.
pub async fn tenant_with_account(slug: &str, email: &str, password: &str) -> laravel::Result<Uuid> {
    // l'ente lo scrive solo il proprietario, confermato subito: la transazione di `tenancy::run`
    // è un'altra e deve vederlo
    // SQL: tabella della piattaforma, `upsert` che restituisce l'id anche se c'era
    let tenant: Uuid = sql::owner()?
        .query(
            "insert into platform.tenant (slug, name) values ($1, $1)
             on conflict (slug) do update set slug = excluded.slug
             returning id",
        )
        .bind(slug)
        .scalar_one()
        .await?;
    let password_hash = hash_password(password).await?;
    in_tenant(tenant, async || {
        // SQL: `exists` con l'email senza maiuscole
        let exists: bool =
            sql::query("select exists (select 1 from account where lower(email) = lower($1))")
                .bind(email)
                .scalar_one()
                .await?;
        if !exists {
            // SQL: i seeder scrivono righe minime senza passare dai modelli
            let person: Uuid = sql::query(
                "insert into person (first_name, last_name, email) values ('Admin', $1, $2) returning id",
            )
            .bind(slug)
            .bind(email)
            .scalar_one()
            .await?;
            sql::query(
                "insert into account (person_id, email, password_hash, status, email_verified_at)
                 values ($1, $2, $3, 'active', now())",
            )
            .bind(person)
            .bind(email)
            .bind(&password_hash)
            .exec()
            .await?;
        }
        // ruolo di sistema con tutti i permessi, assegnato all'account
        // SQL: `on conflict do nothing`: il seeder si può ripetere
        sql::query(
            "insert into role (key, name_i18n, is_system) values ('admin', '{\"it\": \"Amministratore\", \"en\": \"Administrator\"}', true)
             on conflict (tenant_id, key) do nothing",
        )
        .exec()
        .await?;
        // SQL: `insert … select … where not exists`: il seeder si può ripetere
        sql::query(
            "insert into role_assignment (account_id, role_id)
             select a.id, r.id from account a, role r
             where lower(a.email) = lower($1) and r.key = 'admin'
               and not exists (select 1 from role_assignment ra where ra.account_id = a.id and ra.role_id = r.id)",
        )
        .bind(email)
        .exec()
        .await?;
        crate::actions::tenant_defaults::create("it").await?;
        Ok(())
    })
    .await?;
    Ok(tenant)
}

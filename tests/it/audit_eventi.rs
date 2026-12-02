//! Audit automatico ed eventi di dominio dal lato dell'API: l'autore delle scritture è l'account
//! della transazione. Richiede DATABASE_URL e OWNER_DATABASE_URL, vedi .env.example.

use app::tenancy::{begin, begin_as};
use app::{events, seed};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

fn env(name: &str) -> String {
    std::env::var(name)
        .unwrap_or_else(|_| panic!("{name} mancante: caricare .env (vedi .env.example)"))
}

#[laravel::test]
async fn modifica_ed_evento_con_autore_nella_stessa_transazione(app: laravel::Application) {
    crate::common::migrate(&app).await;
    let owner = PgPool::connect(&env("OWNER_DATABASE_URL")).await.unwrap();
    let slug = format!("test-audit-{:012x}", rand::random::<u64>() >> 16);
    let tenant = seed::tenant_with_account(&owner, &slug, "anna@example.org", "password")
        .await
        .unwrap();
    let pool = PgPool::connect(&env("DATABASE_URL")).await.unwrap();

    let mut tx = begin(&pool, tenant).await.unwrap();
    let (account, person): (Uuid, Uuid) = sqlx::query_as("select id, person_id from account")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    // Una modifica annullata non lascia né audit né evento
    let mut tx = begin_as(&pool, tenant, Some(account)).await.unwrap();
    sqlx::query("update person set city = 'Padova' where id = $1")
        .bind(person)
        .execute(&mut *tx)
        .await
        .unwrap();
    events::emit(&mut tx, "person.updated", "person", person, json!({}))
        .await
        .unwrap();
    tx.rollback().await.unwrap();

    let mut tx = begin_as(&pool, tenant, Some(account)).await.unwrap();
    sqlx::query("update person set city = 'Verona' where id = $1")
        .bind(person)
        .execute(&mut *tx)
        .await
        .unwrap();
    events::emit(
        &mut tx,
        "person.updated",
        "person",
        person,
        json!({"fields": ["city"]}),
    )
    .await
    .unwrap();
    tx.commit().await.unwrap();

    let mut tx = begin(&pool, tenant).await.unwrap();
    let audit: Vec<(Option<Uuid>, serde_json::Value)> = sqlx::query_as(
        "select account_id, after from audit_log where entity = 'person' and entity_id = $1 and action = 'update'",
    )
    .bind(person)
    .fetch_all(&mut *tx)
    .await
    .unwrap();
    assert_eq!(audit, vec![(Some(account), json!({"city": "Verona"}))]);

    let events: Vec<(String, Option<Uuid>)> =
        sqlx::query_as("select type, account_id from domain_event where subject_id = $1")
            .bind(person)
            .fetch_all(&mut *tx)
            .await
            .unwrap();
    assert_eq!(events, vec![("person.updated".to_owned(), Some(account))]);
}

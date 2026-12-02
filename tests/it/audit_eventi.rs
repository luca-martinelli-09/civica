//! Audit automatico ed eventi di dominio dal lato dell'API: l'autore delle scritture è l'account
//! della transazione dell'ente, e una transazione annullata non lascia né audit né eventi.

use app::sql::Fetch as _;
use app::{events, seed, sql, tenancy};
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

#[laravel::test]
async fn modifica_ed_evento_con_autore_nella_stessa_transazione(app: laravel::Application) {
    crate::common::migrate(&app).await;
    let owner = PgPool::connect(&crate::common::env("OWNER_DATABASE_URL"))
        .await
        .unwrap();
    let slug = format!("test-audit-{:012x}", rand::random::<u64>() >> 16);
    let tenant = seed::tenant_with_account(&owner, &slug, "anna@example.org", "password")
        .await
        .unwrap();
    let (account, person): (Uuid, Uuid) = tenancy::run(tenant, async || {
        sql::query("select id, person_id from account").one().await
    })
    .await
    .unwrap();

    let update = |city: &'static str| async move {
        sql::query("update person set city = $2 where id = $1")
            .bind(person)
            .bind(city)
            .exec()
            .await?;
        events::emit(
            "person.updated",
            "person",
            person,
            json!({"fields": ["city"]}),
        )
        .await
    };
    // una modifica annullata non lascia né audit né evento
    let undone: laravel::Result<()> = tenancy::run_by(tenant, Some(account), None, async || {
        update("Padova").await?;
        Err(laravel::Error::msg("annullata"))
    })
    .await;
    assert!(undone.is_err());
    tenancy::run_by(tenant, Some(account), None, async || update("Verona").await)
        .await
        .unwrap();

    let (audit, events) = tenancy::run(tenant, async || {
        let audit: Vec<(Option<Uuid>, serde_json::Value)> = sql::query(
            "select account_id, after from audit_log where entity = 'person' and entity_id = $1 and action = 'update'",
        )
        .bind(person)
        .all()
        .await?;
        let events: Vec<(String, Option<Uuid>)> =
            sql::query("select type, account_id from domain_event where subject_id = $1")
                .bind(person)
                .all()
                .await?;
        Ok::<_, laravel::Error>((audit, events))
    })
    .await
    .unwrap();
    assert_eq!(audit, vec![(Some(account), json!({"city": "Verona"}))]);
    assert_eq!(events, vec![("person.updated".to_owned(), Some(account))]);
}

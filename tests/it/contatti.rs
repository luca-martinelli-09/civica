//! Contatti: schema dei punti di contatto, delle relazioni fra organizzazioni e dello storico.

use crate::common::setup;
use app::tenancy::begin;
use uuid::Uuid;

#[laravel::test]
async fn schema_dei_contatti_isolato(app: laravel::Application) {
    let ctx = setup(&app).await;
    let tenant = |slug: String| {
        let owner = ctx.owner.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>("select id from platform.tenant where slug = $1")
                .bind(slug)
                .fetch_one(&owner)
                .await
                .unwrap()
        }
    };
    let (a, b) = (tenant(ctx.a.clone()).await, tenant(ctx.b.clone()).await);

    let mut tx = begin(&ctx.pool, a).await.unwrap();
    let person: Uuid = sqlx::query_scalar(
        "insert into person (first_name, last_name) values ('Ada', 'Neri') returning id",
    )
    .fetch_one(&mut *tx)
    .await
    .unwrap();
    sqlx::query("insert into contact_point (person_id, kind, value) values ($1, 'email', 'ada@example.org')")
        .bind(person)
        .execute(&mut *tx)
        .await
        .unwrap();
    let count: i64 = sqlx::query_scalar("select count(*) from contact_point")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(count, 1);
    tx.commit().await.unwrap();

    let mut tx = begin(&ctx.pool, b).await.unwrap();
    let count: i64 = sqlx::query_scalar("select count(*) from contact_point")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(count, 0);
    tx.rollback().await.unwrap();

    let mut tx = begin(&ctx.pool, a).await.unwrap();
    let senza_titolare =
        sqlx::query("insert into contact_point (kind, value) values ('email', 'x@example.org')")
            .execute(&mut *tx)
            .await;
    assert!(senza_titolare.is_err(), "un contatto senza titolare passa");
}

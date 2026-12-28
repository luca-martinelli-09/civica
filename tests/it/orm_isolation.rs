//! Il gancio della RLS per le query di Laravel (modelli, query builder, `db::query!`): fuori da
//! un ente non si vede e non si scrive niente; dentro, solo le righe di quell'ente.

use laravel::Application;
use laravel::db;
use uuid::Uuid;

use crate::common;

async fn tenant_id(ctx: &common::Ctx, slug: &str) -> Uuid {
    ctx.tenant(slug).await
}

#[laravel::test]
async fn senza_ente_le_query_non_vedono_e_non_scrivono_niente(app: Application) {
    let ctx = common::setup(&app).await;
    let a = tenant_id(&ctx, &ctx.a).await;

    let people = db::query!("select count(*) from person where tenant_id = {a}")
        .scalar::<i64>()
        .await
        .unwrap();
    assert_eq!(people, Some(0));

    let insert = db::query!("insert into person (first_name, last_name) values ('Ada', 'Neri')")
        .insert()
        .await;
    assert!(
        insert.is_err(),
        "una scrittura senza ente passa: {insert:?}"
    );
}

#[laravel::test]
async fn nell_ente_si_vedono_solo_le_sue_righe(app: Application) {
    let ctx = common::setup(&app).await;
    let (a, b) = (tenant_id(&ctx, &ctx.a).await, tenant_id(&ctx, &ctx.b).await);

    let tenants = app::tenancy::run(a, async || {
        db::query!("select distinct tenant_id from person")
            .select()
            .await?
            .iter()
            .map(|row| row.try_get::<Uuid>("tenant_id"))
            .collect::<laravel::Result<Vec<_>>>()
    })
    .await
    .unwrap();
    assert_eq!(tenants, vec![a]);

    let of_b = app::tenancy::run(a, async || {
        db::query!("select count(*) from person where tenant_id = {b}")
            .scalar::<i64>()
            .await
    })
    .await
    .unwrap();
    assert_eq!(of_b, Some(0));
}

/// Compilare una query costava secondi (gli incassi di una persona): nell'ente il JIT è spento.
#[laravel::test]
async fn nell_ente_il_jit_e_spento(app: Application) {
    let ctx = common::setup(&app).await;
    let a = tenant_id(&ctx, &ctx.a).await;
    let jit = app::tenancy::run(a, async || {
        db::query!("select current_setting('jit')")
            .scalar::<String>()
            .await
    })
    .await
    .unwrap();
    assert_eq!(jit.as_deref(), Some("off"));
}

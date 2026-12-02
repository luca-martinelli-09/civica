//! Profili completi: per ognuno dei quattro un ente nasce dall'attivazione con il suo profilo e fa
//! il giro della segreteria (unità, persone, tutela, soci, offerta, iscrizione pagata con
//! ricevuta). Una modifica che rompe un profilo rompe questo test.

use crate::common::setup;
use app::examples::{EXAMPLES, build};

#[laravel::test]
async fn i_quattro_profili_fanno_il_giro_completo(app: laravel::Application) {
    let ctx = setup(&app).await;
    let suffix = format!("{:08x}", rand::random::<u32>());
    for (slug, name, profile, tax_code) in EXAMPLES {
        let slug = format!("{slug}-{suffix}");
        let built = build(
            &ctx.app,
            "localhost:5173",
            (&slug, name, profile, tax_code),
            "segreteria@esempio.invalid",
            "password-della-segreteria",
        )
        .await
        .unwrap_or_else(|e| panic!("{profile}: {e}"))
        .expect("ente nuovo");
        assert_eq!((built.persons, built.members), (4, 2), "{profile}");
        // il profilo è applicato: ognuno ha i suoi tipi di offerta
        let tenant: uuid::Uuid =
            sqlx::query_scalar("select id from platform.tenant where slug = $1")
                .bind(&slug)
                .fetch_one(&ctx.owner)
                .await
                .unwrap();
        let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
        let applied: Vec<String> = sqlx::query_scalar("select profile_code from tenant_profile")
            .fetch_all(&mut *tx)
            .await
            .unwrap();
        tx.rollback().await.unwrap();
        assert_eq!(applied, [profile], "{profile}");
        // l'ente nuovo nasce con le voci del menu che il profilo non usa già spente
        let hidden: Vec<String> =
            sqlx::query_scalar("select unnest(hidden_modules) from platform.tenant where id = $1")
                .bind(tenant)
                .fetch_all(&ctx.owner)
                .await
                .unwrap();
        assert!(
            hidden.iter().any(|m| m == "integrations"),
            "{profile}: {hidden:?}"
        );
        match profile {
            "sport" => assert_eq!(built.offer_type.as_deref(), Some("corso")),
            "banda" => assert_eq!(built.offer_type.as_deref(), Some("corso-collettivo")),
            "oratorio" => assert_eq!(built.offer_type.as_deref(), Some("grest")),
            // la Pro Loco non ha corsi: tesseramento, eventi a biglietto, turni
            _ => assert_eq!(built.offer_type, None),
        }
        if built.offer_type.is_some() {
            assert_eq!(built.receipt.as_deref(), Some("2026/0001"), "{profile}");
        }
        // riattivare lo stesso indirizzo non crea un doppione
        let again = build(
            &ctx.app,
            "localhost:5173",
            (&slug, name, profile, tax_code),
            "segreteria@esempio.invalid",
            "password-della-segreteria",
        )
        .await
        .unwrap();
        assert!(again.is_none());
    }
}

//! Anagrafica unica, fase 1: il soggetto `party` segue persone e organizzazioni, ha lo stesso id,
//! il tipo giusto, e la portata per sezione nasconde le persone ma non le organizzazioni.

use laravel::Application;
use laravel::db;
use uuid::Uuid;

use crate::common;

async fn party(id: Uuid) -> laravel::Result<Option<(String, String)>> {
    let rows = db::query!("select kind, display_name from party where id = {id}")
        .select()
        .await?;
    rows.first()
        .map(|r| Ok((r.try_get("kind")?, r.try_get("display_name")?)))
        .transpose()
}

#[laravel::test]
async fn il_soggetto_segue_persone_e_organizzazioni(app: Application) {
    let ctx = common::setup(&app).await;
    let a = ctx.tenant(&ctx.a).await;

    app::tenancy::run(a, async || -> laravel::Result<()> {
        let person: Uuid = db::query!(
            "insert into person (first_name, last_name, email) values ('Ada', 'Neri', 'ada@example.org') returning id"
        )
        .scalar()
        .await?
        .unwrap();
        assert_eq!(party(person).await?, Some(("person".into(), "Neri Ada".into())));

        db::query!("update person set first_name = 'Adele' where id = {person}")
            .statement()
            .await?;
        assert_eq!(party(person).await?.unwrap().1, "Neri Adele");

        let org: Uuid =
            db::query!("insert into organization (name) values ('Comune di Prova') returning id")
                .scalar()
                .await?
                .unwrap();
        assert_eq!(
            party(org).await?,
            Some(("organization".into(), "Comune di Prova".into()))
        );

        db::query!("delete from organization where id = {org}")
            .statement()
            .await?;
        assert_eq!(party(org).await?, None);
        Ok(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn una_persona_non_puo_essere_un_organizzazione(app: Application) {
    let ctx = common::setup(&app).await;
    let a = ctx.tenant(&ctx.a).await;

    let doppio = app::tenancy::run(a, async || -> laravel::Result<()> {
        let person: Uuid = db::query!(
            "insert into person (first_name, last_name) values ('Ada', 'Neri') returning id"
        )
        .scalar()
        .await?
        .unwrap();
        db::query!("insert into organization (id, name) values ({person}, 'Doppia')")
            .statement()
            .await?;
        Ok(())
    })
    .await;
    assert!(doppio.is_err(), "stesso id per persona e organizzazione");

    let tipo = app::tenancy::run(a, async || -> laravel::Result<()> {
        let id = Uuid::new_v4();
        db::query!("insert into party (id, kind, display_name) values ({id}, 'person', 'Finta')")
            .statement()
            .await?;
        db::query!("insert into organization (id, name) values ({id}, 'Finta')")
            .statement()
            .await?;
        Ok(())
    })
    .await;
    assert!(
        tipo.is_err(),
        "un'organizzazione su un soggetto di tipo persona"
    );
}

#[laravel::test]
async fn la_portata_nasconde_le_persone_non_le_organizzazioni(app: Application) {
    let ctx = common::setup(&app).await;
    let a = ctx.tenant(&ctx.a).await;

    let (visibili, attesi) = app::tenancy::run(a, async || -> laravel::Result<_> {
        let vista: Uuid = db::query!(
            "insert into person (first_name, last_name) values ('Ada', 'Vista') returning id"
        )
        .scalar()
        .await?
        .unwrap();
        let nascosta: Uuid = db::query!(
            "insert into person (first_name, last_name) values ('Bea', 'Nascosta') returning id"
        )
        .scalar()
        .await?
        .unwrap();
        let org: Uuid =
            db::query!("insert into organization (name) values ('Comune Visibile') returning id")
                .scalar()
                .await?
                .unwrap();

        let reach = format!("{{{vista}}}");
        db::query!("select set_config('app.reach', {reach}, true)")
            .select()
            .await?;
        let ids =
            db::query!("select id from party where id in ({vista}, {nascosta}, {org}) order by id")
                .select()
                .await?
                .iter()
                .map(|r| r.try_get::<Uuid>("id"))
                .collect::<laravel::Result<Vec<_>>>()?;

        let scrittura =
            db::query!("update party set email = 'x@example.org' where id = {nascosta}")
                .statement()
                .await?;
        assert_eq!(
            scrittura.rows_affected(),
            0,
            "un soggetto fuori portata si modifica"
        );

        let mut attesi = vec![vista, org];
        attesi.sort();
        Ok((ids, attesi))
    })
    .await
    .unwrap();
    assert_eq!(visibili, attesi);
}

/// I nomi dell'elenco unico per una query.
async fn parties(app: &Application, ctx: &common::Ctx, sid: &str, query: &str) -> Vec<String> {
    use laravel::testing::prelude::*;
    app.get(format!("/api/parties{query}"))
        .header("host", common::host(&ctx.a))
        .cookie("sid", sid)
        .await
        .assert_ok()
        .json()["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            format!(
                "{}:{}",
                p["kind"].as_str().unwrap(),
                p["display_name"].as_str().unwrap()
            )
        })
        .collect()
}

#[laravel::test]
async fn elenco_unico_con_tipo_e_ricerca(app: Application) {
    use laravel::testing::prelude::*;
    let ctx = common::setup(&app).await;
    let a = ctx.tenant(&ctx.a).await;
    app::tenancy::run(a, async || -> laravel::Result<()> {
        db::query!("insert into person (first_name, last_name) values ('Ada', 'Rossi'), ('Bea', 'Verdi')")
            .statement()
            .await?;
        db::query!("insert into person (first_name, last_name, deleted_at) values ('Cesto', 'Rossi', now())")
            .statement()
            .await?;
        db::query!("insert into organization (name, tax_code) values ('Rossi Costruzioni', '01234567890')")
            .statement()
            .await?;
        Ok(())
    })
    .await
    .unwrap();
    let sid = common::session(&app, &ctx.a, "anna@example.org", "password-di-a").await;

    let rossi = parties(&app, &ctx, &sid, "?q=rossi").await;
    assert_eq!(
        rossi,
        ["person:Rossi Ada", "organization:Rossi Costruzioni"]
    );
    assert_eq!(
        parties(&app, &ctx, &sid, "?q=rossi&kind=organization").await,
        ["organization:Rossi Costruzioni"]
    );
    assert_eq!(
        parties(&app, &ctx, &sid, "?q=01234567890").await,
        ["organization:Rossi Costruzioni"]
    );
    app.get("/api/parties?kind=animale")
        .header("host", common::host(&ctx.a))
        .cookie("sid", &sid)
        .await
        .assert_status(400);
}

#[laravel::test]
async fn le_coppie_di_colonne_danno_il_soggetto(app: Application) {
    let ctx = common::setup(&app).await;
    let a = ctx.tenant(&ctx.a).await;
    app::tenancy::run(a, async || -> laravel::Result<()> {
        let org: Uuid =
            db::query!("insert into organization (name) values ('Comune di Prova') returning id")
                .scalar()
                .await?
                .unwrap();
        let party: Option<Uuid> = db::query!(
            "insert into contact_point (organization_id, kind, value) values ({org}, 'email', 'comune@example.org') returning party_id"
        )
        .scalar()
        .await?;
        assert_eq!(party, Some(org));
        Ok(())
    })
    .await
    .unwrap();
}

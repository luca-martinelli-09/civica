//! La tabella `media`: collezioni, vincoli, cancellazione a catena e file orfani.

use std::time::Duration;

use crate::common::setup;
use app::actions::media::{self, Collection};
use app::models::{Person, Project};
use app::sql::{self, Fetch as _};
use app::tenancy;
use laravel::model::create;
use uuid::Uuid;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0";

async fn count(owner: Uuid) -> i64 {
    sql::query("select count(*) from media where model_id = $1")
        .bind(owner)
        .scalar_one()
        .await
        .unwrap()
}

#[laravel::test]
async fn una_foto_per_persona_e_via_con_lei(app: laravel::Application) {
    let ctx = setup(&app).await;
    let tenant = ctx.tenant(&ctx.a).await;
    let replaced = tenancy::run(tenant, async || {
        let p = create!(Person::factory() { first_name: "Ada", last_name: "Neri" }).await?;
        let first = media::add(
            Collection::PersonPhoto,
            p.id,
            "a.png",
            PNG,
            None,
            false,
            None,
        )
        .await?;
        let second = media::add(
            Collection::PersonPhoto,
            p.id,
            "b.png",
            PNG,
            None,
            false,
            None,
        )
        .await?;
        assert_eq!(count(p.id).await, 1);
        assert_ne!(first.id, second.id);
        assert_eq!(media::read(&second).await?, PNG);
        // la riga vecchia ha portato via il suo file solo a conferma: il disco la tiene fino a lì
        assert_eq!(media::list(Collection::PersonPhoto, p.id).await?.len(), 1);
        // un id con un altro proprietario o un'altra collezione non esiste
        assert!(
            media::find(Collection::PersonPhoto, Uuid::new_v4(), second.id)
                .await
                .is_err()
        );
        assert!(
            media::find(Collection::OrganizationPhoto, p.id, second.id)
                .await
                .is_err()
        );
        assert!(
            media::find(Collection::PersonPhoto, p.id, second.id)
                .await
                .is_ok()
        );

        let copy = media::copy(&second, p.id).await?;
        assert_eq!(media::read(&copy).await?, PNG);
        assert_ne!(copy.path, second.path);

        // un'immagine non valida non scrive nulla
        let bad = media::add(
            Collection::PersonPhoto,
            p.id,
            "x.png",
            b"%PDF-1.4",
            None,
            false,
            None,
        )
        .await;
        assert!(matches!(bad, Err(app::error::AppError::ImageInvalid)));

        sql::query("delete from person where id = $1")
            .bind(p.id)
            .exec()
            .await?;
        assert_eq!(count(p.id).await, 0);
        Ok::<_, app::error::AppError>(first.path)
    })
    .await
    .unwrap();
    // la sostituzione ha tolto il file vecchio dal disco a conferma della transazione
    assert!(!laravel::storage::exists(&replaced).await.unwrap());
}

#[laravel::test]
async fn cancellare_a_catena(app: laravel::Application) {
    let ctx = setup(&app).await;
    let tenant = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        // il progetto toglie i suoi stati e le sue cose da fare (chiavi a cascata): i file di
        // queste ultime vanno via col trigger su `task`
        let project = create!(Project { name: "P" }).await?;
        let status: Uuid = sql::query("insert into task_status (project_id, name, category, position) values ($1, 'Da fare', 'open', 0) returning id")
            .bind(project.id).scalar_one().await?;
        let task: Uuid = sql::query("insert into task (project_id, title, status_id) values ($1, 'T', $2) returning id")
            .bind(project.id).bind(status).scalar_one().await?;
        media::add(Collection::ProjectAvatar, project.id, "p.png", PNG, None, false, None).await?;
        media::add(Collection::TaskFiles, task, "a.pdf", b"%PDF-1.7", None, false, None).await?;
        media::add(Collection::TaskFiles, task, "b.pdf", b"%PDF-1.7", None, false, None).await?;
        assert_eq!(count(task).await, 2);
        sql::query("delete from project where id = $1").bind(project.id).exec().await?;
        assert_eq!(count(project.id).await, 0);
        assert_eq!(count(task).await, 0);

        // la catena di un documento col suo file (cifrato con la chiave del documento)
        let ada = create!(Person::factory() { first_name: "Ada", last_name: "Neri" }).await?;
        let kind: Uuid = sql::query("insert into document_type (code, name_i18n, privacy_class) values ('cert', '{\"it\": \"Certificato\"}', 'special') returning id")
            .scalar_one().await?;
        let doc: Uuid = sql::query("insert into person_document (person_id, document_type_id) values ($1, $2) returning id")
            .bind(ada.id).bind(kind).scalar_one().await?;
        let m = media::add(Collection::DocumentFile, doc, "c.pdf", b"%PDF-1.7", None, true, None).await?;
        assert!(m.encrypted);
        assert_eq!(media::read(&m).await?, b"%PDF-1.7");
        assert_eq!(media::read(&m).await?, b"%PDF-1.7");
        sql::query("delete from person_document where id = $1").bind(doc).exec().await?;
        assert_eq!(count(doc).await, 0);
        Ok::<_, app::error::AppError>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn i_vincoli_della_tabella(app: laravel::Application) {
    let ctx = setup(&app).await;
    let tenant = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        let owner = Uuid::new_v4();
        let insert = |model: &'static str, collection: &'static str, custom: &'static str| async move {
            sql::query(
                "insert into media (model_type, model_id, collection, file_name, content_type, path, custom_properties)
                 values ($1, $2, $3, 'f', 'image/png', 'p', $4::jsonb)",
            )
            .bind(model).bind(owner).bind(collection).bind(custom)
            .exec().await
        };
        // l'indice unico parziale: una sola foto
        sql::savepoint(async || insert("person", "photo", "{}").await).await?;
        let err = sql::savepoint(async || insert("person", "photo", "{}").await).await.unwrap_err();
        assert_eq!(sql::constraint(&err), Some("media_single_key"));
        // ma i file di un bene sono tanti
        sql::savepoint(async || insert("asset", "files", "{}").await).await?;
        sql::savepoint(async || insert("asset", "files", "{}").await).await?;
        let err = sql::savepoint(async || insert("asset", "photo", "{}").await).await.unwrap_err();
        assert_eq!(sql::constraint(&err), Some("media_collection_check"));
        let err = sql::savepoint(async || insert("task", "files", "[]").await).await.unwrap_err();
        assert_eq!(sql::constraint(&err), Some("media_custom_properties_check"));
        let custom: serde_json::Value = sql::query("select custom_properties from media where model_type = 'asset' and model_id = $1 limit 1")
            .bind(owner).scalar_one().await?;
        assert_eq!(custom, serde_json::json!({}));
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn i_file_orfani_vecchi_se_ne_vanno(app: laravel::Application) {
    let ctx = setup(&app).await;
    let tenant = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        let p = create!(Person::factory() { first_name: "Ada", last_name: "Neri" }).await?;
        let kept = media::add(
            Collection::PersonPhoto,
            p.id,
            "a.png",
            PNG,
            None,
            false,
            None,
        )
        .await?;
        let orphan = app::files::put(tenant, "foto", b"orfano").await?;
        // appena scritto: resta
        assert_eq!(media::sweep().await?, 0);
        assert!(laravel::storage::exists(&orphan).await?);
        // più vecchio della soglia: va via, quello con la riga no
        assert_eq!(media::sweep_older_than(Duration::ZERO).await?, 1);
        assert!(!laravel::storage::exists(&orphan).await?);
        assert!(laravel::storage::exists(&kept.path).await?);
        Ok::<_, app::error::AppError>(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn il_lavoro_notturno_non_tocca_le_immagini_del_marchio(app: laravel::Application) {
    let ctx = setup(&app).await;
    let tenant = ctx.tenant(&ctx.a).await;
    tenancy::run(tenant, async || {
        let brand = app::files::put(tenant, "immagini", b"logo").await?;
        assert_eq!(media::sweep_older_than(Duration::ZERO).await?, 0);
        assert!(laravel::storage::exists(&brand).await?);
        Ok::<_, app::error::AppError>(())
    })
    .await
    .unwrap();
}

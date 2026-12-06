//! Backup e ripristino di un ente: dopo cancellazioni e modifiche, il ripristino riporta l'ente
//! identico al momento del backup (stesse righe, stesso contenuto, tabella per tabella) e non
//! tocca gli altri enti.

use crate::common::{login, send, setup};
use app::backup::{dump, fingerprint, restore};
use app::examples::{EXAMPLES, build};
use serde_json::{Value, json};
use std::io::{Read, Write};
use uuid::Uuid;

/// Il backup come se fosse di prima di una migrazione: senza la colonna `column` in `file`.
fn without_column(bytes: &[u8], file: &str, column: &str) -> Vec<u8> {
    let mut old = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..old.len() {
        let mut f = old.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).unwrap();
        if name == file {
            let text = String::from_utf8(bytes).unwrap();
            bytes = text
                .lines()
                .map(|l| {
                    let mut row: Value = serde_json::from_str(l).unwrap();
                    row.as_object_mut().unwrap().remove(column);
                    row.to_string()
                })
                .collect::<Vec<_>>()
                .join("\n")
                .into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        out.write_all(&bytes).unwrap();
    }
    out.finish().unwrap().into_inner()
}

/// Il backup come lo scriveva il formato vecchio: manifest senza `format`, istanti con il fuso.
fn old_format(bytes: &[u8]) -> Vec<u8> {
    let mut old = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..old.len() {
        let mut f = old.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).unwrap();
        if name == "manifest.json" {
            let mut m: Value = serde_json::from_slice(&bytes).unwrap();
            m.as_object_mut().unwrap().remove("format");
            bytes = m.to_string().into_bytes();
        } else if name == "public.person.jsonl" {
            let text = String::from_utf8(bytes).unwrap();
            bytes = text
                .replace(
                    "\"created_at\":\"",
                    "\"created_at\":\"2026-01-01T10:00:00+01:00\",\"x\":\"",
                )
                .into_bytes();
        }
        out.start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        out.write_all(&bytes).unwrap();
    }
    out.finish().unwrap().into_inner()
}

#[laravel::test]
async fn un_ente_torna_com_era_e_gli_altri_non_si_toccano(app: laravel::Application) {
    let ctx = setup(&app).await;
    let (slug, name, profile, tax_code) = EXAMPLES[1];
    let slug = format!("{slug}-{:08x}", rand::random::<u32>());
    let email = "segreteria@esempio.invalid";
    build(
        &ctx.app,
        "localhost:5173",
        (&slug, name, profile, tax_code),
        email,
        "password-della-segreteria",
    )
    .await
    .unwrap()
    .unwrap();
    let id = |s: String| {
        let owner = ctx.owner.clone();
        async move {
            sqlx::query_scalar::<_, Uuid>("select id from platform.tenant where slug = $1")
                .bind(s)
                .fetch_one(&owner)
                .await
                .unwrap()
        }
    };
    let tenant = id(slug.clone()).await;
    let other = id(ctx.a.clone()).await;
    let before = fingerprint(&ctx.owner, tenant).await.unwrap();
    let other_before = fingerprint(&ctx.owner, other).await.unwrap();
    assert!(
        before["public.person"].0 >= 5 && before.contains_key("public.fiscal_document"),
        "{before:?}"
    );

    // un file dell'ente sul disco: va nel backup e torna col ripristino
    let file = app::files::put(tenant, "documenti", b"%PDF documento di prova")
        .await
        .unwrap();

    let started = std::time::Instant::now();
    let (bytes, counts) = dump(&ctx.owner, tenant).await.unwrap();
    let dumped = started.elapsed();
    assert_eq!(counts["public.person"] as i64, before["public.person"].0);
    laravel::storage::delete(&file).await.unwrap();

    // l'ente cambia: una persona nuova, una scheda modificata, il libro soci svuotato
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    sqlx::query("insert into person (first_name, last_name) values ('Dopo', 'Il backup')")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("update person set city = 'Altrove' where first_name = 'Luca'")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("delete from membership_status_change")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("delete from membership_period")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("delete from membership")
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_ne!(fingerprint(&ctx.owner, tenant).await.unwrap(), before);

    let started = std::time::Instant::now();
    let restored = restore(&ctx.owner, &bytes).await.unwrap();
    let restored_in = started.elapsed();
    eprintln!(
        "ente {slug}: backup di {} righe in {dumped:?}, ripristino di {} righe in {restored_in:?}",
        counts.values().sum::<usize>(),
        restored.values().sum::<usize>()
    );
    assert_eq!(
        fingerprint(&ctx.owner, tenant).await.unwrap(),
        before,
        "l'ente torna identico"
    );
    assert_eq!(
        app::files::get(tenant, "documenti", &file).await.unwrap(),
        b"%PDF documento di prova",
        "anche i file"
    );
    assert_eq!(
        fingerprint(&ctx.owner, other).await.unwrap(),
        other_before,
        "gli altri non si toccano"
    );

    // e funziona ancora: la segreteria dell'altro ente lavora, l'ente ripristinato risponde
    let a = login(&ctx.app, &ctx.a, "anna@example.org", "password-di-a")
        .await
        .session_cookie
        .unwrap();
    let r = send(
        &ctx.app,
        "POST",
        &ctx.a,
        "/api/persons",
        Some(&a),
        Some(json!({"first_name": "Nuova", "last_name": "Dopo"})),
    )
    .await;
    assert_eq!(r.status, 201);
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    let members: i64 = sqlx::query_scalar("select count(*) from membership")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(members, 2);
    drop(tx);

    // un backup di formato vecchio si rifiuta prima di scrivere: l'ente resta com'è
    let now = fingerprint(&ctx.owner, tenant).await.unwrap();
    let err = restore(&ctx.owner, &old_format(&bytes)).await.unwrap_err();
    let err = err
        .downcast_ref::<app::error::AppError>()
        .expect("errore di dominio");
    assert_eq!(err.code(), "backup.format_obsolete");
    assert_eq!(fingerprint(&ctx.owner, tenant).await.unwrap(), now);

    // un backup di prima di una migrazione che ha aggiunto una colonna `not null default`
    let older = without_column(&bytes, "public.role.jsonl", "reach");
    restore(&ctx.owner, &older).await.unwrap();
    let mut tx = app::tenancy::begin(&ctx.pool, tenant).await.unwrap();
    let roles: i64 = sqlx::query_scalar("select count(*) from role")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(
        roles as usize, counts["public.role"],
        "i ruoli tornano col valore predefinito"
    );
}

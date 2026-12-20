//! Backup e ripristino di un ente: dopo cancellazioni e modifiche, il ripristino riporta l'ente
//! identico al momento del backup (stesse righe, stesso contenuto, tabella per tabella) e non
//! tocca gli altri enti.

use crate::common::{login, send, setup};
use app::backup::{dump, fingerprint, restore};
use app::examples::{EXAMPLES, build};
use app::models::{Membership, MembershipPeriod, MembershipStatusChange, Person, Role};
use app::tenancy;
use laravel::db::values;
use laravel::model::create;
use serde_json::{Value, json};
use std::io::{Read, Write};

/// Il backup come se fosse di prima di una migrazione: senza la colonna `column` in `file`.
fn without_column(bytes: &[u8], file: &str, column: &str) -> Vec<u8> {
    let mut old = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for i in 0..old.len() {
        let mut f = old.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes).unwrap();
        if name == file && column == "__missing" {
            continue;
        }
        if name == file && column == "__empty" {
            bytes.clear();
        } else if name == file {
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

/// Il file aggiunto è figlio di un percorso che è già un file. Il primo salvataggio
/// riesce, il secondo fallisce e deve essere annullata anche la prima scrittura.
fn conflicting_files(bytes: &[u8], path: &str) -> Vec<u8> {
    let mut old = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut out = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    for i in 0..old.len() {
        let mut f = old.by_index(i).unwrap();
        let name = f.name().unwrap().to_string();
        out.start_file(name.as_str(), options).unwrap();
        if name == "manifest.json" {
            let mut manifest: Value = serde_json::from_reader(f).unwrap();
            manifest["file_paths"]
                .as_array_mut()
                .unwrap()
                .push(json!(format!("{path}/figlio")));
            manifest["files"] = json!(manifest["files"].as_u64().unwrap() + 1);
            serde_json::to_writer(&mut out, &manifest).unwrap();
        } else {
            std::io::copy(&mut f, &mut out).unwrap();
        }
    }
    out.start_file(format!("files/{path}/figlio"), options)
        .unwrap();
    out.write_all(b"prova").unwrap();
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
    let tenant = ctx.tenant(&slug).await;
    let other = ctx.tenant(&ctx.a).await;
    let before = fingerprint(tenant).await.unwrap();
    let other_before = fingerprint(other).await.unwrap();
    assert!(
        before["public.person"].0 >= 5 && before.contains_key("public.fiscal_document"),
        "{before:?}"
    );

    // un file dell'ente sul disco: va nel backup e torna col ripristino
    let file = app::files::put(tenant, "documenti", b"%PDF documento di prova")
        .await
        .unwrap();

    let started = std::time::Instant::now();
    let (bytes, counts) = dump(tenant).await.unwrap();
    let dumped = started.elapsed();
    assert_eq!(counts["public.person"] as i64, before["public.person"].0);
    laravel::storage::delete(&file).await.unwrap();

    // l'ente cambia: una persona nuova, una scheda modificata, il libro soci svuotato
    tenancy::run(tenant, async || {
        create!(Person::factory() { first_name: "Dopo", last_name: "Il backup" }).await?;
        Person::query()
            .filter(Person::first_name.eq("Luca"))
            .update_values(values! { city: "Altrove" })
            .await?;
        MembershipStatusChange::query().delete().await?;
        MembershipPeriod::query().delete().await?;
        Membership::query().delete().await?;
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
    assert_ne!(fingerprint(tenant).await.unwrap(), before);

    let started = std::time::Instant::now();
    let after = fingerprint(tenant).await.unwrap();
    for change in ["__missing", "__empty", "tenant_id"] {
        assert!(
            restore(&without_column(&bytes, "public.person.jsonl", change))
                .await
                .is_err()
        );
        assert_eq!(fingerprint(tenant).await.unwrap(), after);
    }
    assert!(restore(&conflicting_files(&bytes, &file)).await.is_err());
    assert_eq!(fingerprint(tenant).await.unwrap(), after);
    assert!(
        laravel::storage::get(&file)
            .await
            .unwrap_err()
            .is::<laravel::storage::NotFound>()
    );
    let restored = restore(&bytes).await.unwrap();
    let restored_in = started.elapsed();
    eprintln!(
        "ente {slug}: backup di {} righe in {dumped:?}, ripristino di {} righe in {restored_in:?}",
        counts.values().sum::<usize>(),
        restored.values().sum::<usize>()
    );
    assert_eq!(
        fingerprint(tenant).await.unwrap(),
        before,
        "l'ente torna identico"
    );
    assert_eq!(
        app::files::get(tenant, "documenti", &file).await.unwrap(),
        b"%PDF documento di prova",
        "anche i file"
    );
    assert_eq!(
        fingerprint(other).await.unwrap(),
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
    tenancy::run(tenant, async || {
        assert_eq!(Membership::query().count().await?, 2);
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();

    // un backup di formato vecchio si rifiuta prima di scrivere: l'ente resta com'è
    let now = fingerprint(tenant).await.unwrap();
    let err = restore(&old_format(&bytes)).await.unwrap_err();
    let err = err
        .downcast_ref::<app::error::AppError>()
        .expect("errore di dominio");
    assert_eq!(err.code(), "backup.format_obsolete");
    assert_eq!(fingerprint(tenant).await.unwrap(), now);

    // un backup di prima di una migrazione che ha aggiunto una colonna `not null default`
    let older = without_column(&bytes, "public.role.jsonl", "reach");
    restore(&older).await.unwrap();
    tenancy::run(tenant, async || {
        let roles = Role::query().count().await?;
        assert_eq!(
            roles as usize, counts["public.role"],
            "i ruoli tornano col valore predefinito"
        );
        Ok::<_, laravel::Error>(())
    })
    .await
    .unwrap();
}

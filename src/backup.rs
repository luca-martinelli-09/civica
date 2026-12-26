//! Backup e ripristino di un singolo ente (piano F14). Il backup è un archivio ZIP con un file JSON
//! Lines per tabella: tutte le righe dell'ente, segreti e dati cifrati compresi (la chiave dell'ente
//! viaggia cifrata con la chiave della piattaforma, `platform.tenant_key`), più le righe della
//! piattaforma che lo riguardano. Il ripristino riporta l'ente esattamente a quel momento senza
//! toccare gli altri: in una transazione cancella le righe dell'ente e reinserisce quelle del backup
//! con `session_replication_role = replica`, che solo in quella sessione spegne trigger e chiavi
//! esterne: niente audit, eventi o webhook (il ripristino non è un'attività dell'ente), nessun ordine
//! fra le tabelle e nessun blocco sulle tabelle degli altri enti. Si esegue con l'utente
//! proprietario del database (connessione `owner` di Laravel), che ha il permesso su quel parametro
//! (`db/init/00-roles.sql`); comandi `tenant-backup` e `tenant-restore`.

use crate::crypto::{self, MasterKey};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::path::Path;

use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

/// Righe di passaggio che non si ripristinano: webhook da accodare, stati dei login esterni.
const SKIP: &[&str] = &["platform.webhook_pending", "platform.sso_state"];

type Error = Box<dyn std::error::Error + Send + Sync>;

const HEADER: &[u8] = b"ASD-BACKUP-1\n";
const CONTEXT: &str = "backup.v1";

/// La chiave della piattaforma serve anche a riaprire la chiave dati dell'ente.
pub fn unseal(key: &MasterKey, bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let (id, data) = bytes
        .strip_prefix(HEADER)
        .and_then(|b| b.split_at_checked(16))
        .ok_or("backup non cifrato o intestazione non valida")?;
    Ok(crypto::decrypt_platform(
        key,
        CONTEXT,
        Uuid::from_slice(id)?,
        data,
    )?)
}

/// Pubblica solo dopo avere riletto e autenticato la copia scritta nella stessa cartella.
pub fn publish(path: &Path, key: &MasterKey, bytes: &[u8]) -> Result<u64, Error> {
    use std::fs;
    #[cfg(unix)]
    use std::os::unix::fs::OpenOptionsExt;
    let id = Uuid::new_v4();
    let tmp = path.with_file_name(format!(".{id}.tmp"));
    let mut options = fs::OpenOptions::new();
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.create_new(true).write(true).open(&tmp)?;
    let result = (|| {
        file.write_all(HEADER)?;
        file.write_all(id.as_bytes())?;
        file.write_all(&crypto::encrypt_platform(key, CONTEXT, id, bytes))?;
        file.sync_all()?;
        let size = file.metadata()?.len();
        drop(file);
        if unseal(key, &fs::read(&tmp)?)? != bytes {
            return Err("verifica del backup non riuscita".into());
        }
        fs::rename(&tmp, path)?;
        #[cfg(unix)]
        fs::File::open(
            path.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new(".")),
        )?
        .sync_all()?;
        Ok(size)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub fn rotate(dir: &Path, slug: &str, today: chrono::NaiveDate, keep: u32) -> Result<usize, Error> {
    let prefix = format!("{slug}-");
    let mut removed = 0;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        if let Some(s) = name
            .to_str()
            .and_then(|s| s.strip_prefix(&prefix))
            .and_then(|s| s.strip_suffix(".zip.enc"))
            && s.len() == 10
            && let Ok(date) = s.parse::<chrono::NaiveDate>()
            && date.to_string() == s
            && (today - date).num_days() > i64::from(keep)
            && entry.file_type()?.is_file()
        {
            std::fs::remove_file(entry.path())?;
            removed += 1;
        }
    }
    Ok(removed)
}

/// Una tabella con le righe dell'ente.
#[derive(Clone)]
struct Table {
    /// `schema.nome`.
    name: String,
    /// Colonne scrivibili (senza le generate).
    columns: Vec<String>,
    /// Ha una colonna `id` generata sempre: si inserisce con `overriding system value`.
    identity: bool,
}

impl Table {
    fn quoted(&self) -> String {
        let (schema, name) = self.name.split_once('.').unwrap_or(("public", &self.name));
        format!("\"{schema}\".\"{name}\"")
    }
}

/// Le tabelle con `tenant_id` dei due schemi.
async fn catalog(conn: &mut PgConnection) -> Result<Vec<Table>, Error> {
    let rows: Vec<(String, Vec<String>, bool)> = sqlx::query_as(
        "select c.table_schema || '.' || c.table_name,
                array_agg(c.column_name::text order by c.ordinal_position) filter (where c.is_generated = 'NEVER'),
                coalesce(bool_or(c.identity_generation = 'ALWAYS'), false)
         from information_schema.columns c
         join information_schema.tables t on t.table_schema = c.table_schema and t.table_name = c.table_name
         where c.table_schema in ('public', 'platform') and t.table_type = 'BASE TABLE'
           and exists (select 1 from information_schema.columns x where x.table_schema = c.table_schema
                       and x.table_name = c.table_name and x.column_name = 'tenant_id')
         group by 1 order by 1",
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .filter(|(n, _, _)| !SKIP.contains(&n.as_str()))
        .map(|(name, columns, identity)| Table {
            name,
            columns,
            identity,
        })
        .collect())
}

async fn as_tenant(conn: &mut PgConnection, tenant: Uuid) -> Result<(), sqlx::Error> {
    sqlx::query("select set_config('app.tenant_id', $1, true)")
        .bind(tenant.to_string())
        .execute(conn)
        .await?;
    Ok(())
}

/// Il backup dell'ente: lo ZIP e il numero di righe per tabella.
pub async fn dump(tenant: Uuid) -> Result<(Vec<u8>, BTreeMap<String, usize>), Error> {
    let mut owner = crate::sql::owner()?.begin().await?;
    let mut tx = owner.native().await?;
    // una fotografia coerente di tutte le tabelle
    sqlx::query("set transaction isolation level repeatable read, read only")
        .execute(&mut *tx)
        .await?;
    as_tenant(&mut tx, tenant).await?;
    let tables = catalog(&mut tx).await?;
    let slug: String = sqlx::query_scalar("select slug from platform.tenant where id = $1")
        .bind(tenant)
        .fetch_one(&mut *tx)
        .await?;
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let mut counts = BTreeMap::new();
    for t in &tables {
        let rows: Vec<Value> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "select to_jsonb(r) from {} r where r.tenant_id = $1",
            t.quoted()
        )))
        .bind(tenant)
        .fetch_all(&mut *tx)
        .await?;
        if rows.is_empty() {
            continue;
        }
        zip.start_file(format!("{}.jsonl", t.name), options)?;
        for row in &rows {
            serde_json::to_writer(&mut zip, row)?;
            zip.write_all(b"\n")?;
        }
        counts.insert(t.name.clone(), rows.len());
    }
    let tenant_row: Value =
        sqlx::query_scalar("select to_jsonb(t) from platform.tenant t where id = $1")
            .bind(tenant)
            .fetch_one(&mut *tx)
            .await?;
    // i file dell'ente, così come stanno sul disco (cifrati con la sua chiave, che è nel backup)
    let files = tenant_files(tenant).await?;
    for path in &files {
        let bytes = laravel::storage::get(path)
            .await
            .map_err(|e| e.to_string())?;
        zip.start_file(format!("files/{path}"), options)?;
        zip.write_all(&bytes)?;
    }
    zip.start_file("manifest.json", options)?;
    serde_json::to_writer_pretty(
        &mut zip,
        &json!({"format": crate::support::EXPORT_FORMAT, "tenant": tenant, "slug": slug,
                "taken_at": crate::support::time::now_utc(), "tenant_row": tenant_row, "rows": counts,
                "files": files.len(), "file_paths": files}),
    )?;
    drop(tx);
    owner.commit().await?;
    Ok((zip.finish()?.into_inner(), counts))
}

/// Ripristina l'ente dal backup; restituisce le righe reinserite per tabella.
pub async fn restore(bytes: &[u8]) -> Result<BTreeMap<String, usize>, Error> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    let mut manifest_bytes = Vec::new();
    archive
        .by_name("manifest.json")?
        .read_to_end(&mut manifest_bytes)?;
    let manifest: Value = serde_json::from_slice(&manifest_bytes)?;
    // prima di scrivere qualsiasi cosa: i file vecchi (istanti con fuso, intervalli) non si leggono
    if manifest["format"] != crate::support::EXPORT_FORMAT {
        return Err(crate::error::AppError::BackupFormatObsolete.into());
    }
    let tenant: Uuid = serde_json::from_value(manifest["tenant"].clone())?;
    let mut owner = crate::sql::owner()?.begin().await?;
    let mut tx = owner.native().await?;
    as_tenant(&mut tx, tenant).await?;
    let tables = catalog(&mut tx).await?;
    if manifest["tenant_row"]["id"] != manifest["tenant"]
        || manifest["tenant_row"]["slug"] != manifest["slug"]
    {
        return Err("identità dell'ente non coerente".into());
    }
    let mut expected: BTreeMap<String, usize> = serde_json::from_value(manifest["rows"].clone())?;
    let mut data = BTreeMap::new();
    let mut files = BTreeMap::new();
    let prefix = format!("files/enti/{tenant}/");
    // Legge anche i dati compressi e i CRC prima delle cancellazioni. Le tabelle vuote
    // non hanno una voce nel manifesto dei backup storici.
    for i in 0..archive.len() {
        let mut f = archive.by_index(i)?;
        let name = f.name()?.into_owned();
        if name == "manifest.json" {
            continue;
        }
        let mut bytes = Vec::new();
        f.read_to_end(&mut bytes)?;
        if let Some(path) = name.strip_prefix(&prefix) {
            if path.contains('\\')
                || path.split('/').any(|p| matches!(p, "" | "." | ".."))
                || files
                    .insert(name["files/".len()..].to_string(), bytes)
                    .is_some()
            {
                return Err("percorso del backup non valido".into());
            }
            continue;
        }
        let table = name
            .strip_suffix(".jsonl")
            .filter(|n| tables.iter().any(|t| t.name == *n))
            .ok_or("file inatteso nel backup")?;
        let rows = std::str::from_utf8(&bytes)?
            .lines()
            .map(serde_json::from_str)
            .collect::<Result<Vec<Value>, _>>()?;
        if expected.remove(table) != Some(rows.len())
            || rows.is_empty()
            || rows.iter().any(|r| r["tenant_id"] != manifest["tenant"])
        {
            return Err(format!("righe del backup non valide per {table}").into());
        }
        data.insert(table.to_string(), rows);
    }
    if !expected.is_empty() || manifest["files"] != files.len() {
        return Err("backup incompleto".into());
    }
    if let Some(paths) = manifest.get("file_paths") {
        let paths: Vec<String> = serde_json::from_value(paths.clone())?;
        if paths.len() != files.len()
            || paths.into_iter().collect::<BTreeSet<_>>() != files.keys().cloned().collect()
        {
            return Err("inventario dei file non coerente".into());
        }
    }
    // Conserva in memoria i file precedenti fino alla conferma del database.
    let mut originals = BTreeMap::new();
    for path in files.keys() {
        let old = match laravel::storage::get(path).await {
            Ok(data) => Some(data.to_vec()),
            Err(e) if e.is::<laravel::storage::NotFound>() => None,
            Err(e) => return Err(e.to_string().into()),
        };
        originals.insert(path.clone(), old);
    }
    // solo questa sessione: trigger e chiavi esterne spenti, nessun blocco sulle tabelle
    sqlx::query("set local session_replication_role = replica")
        .execute(&mut *tx)
        .await?;
    // l'ente esiste ancora (stesso id): se no lo si ricrea dalla riga del backup
    // con le sole colonne del backup: quelle nate dopo prendono il valore predefinito
    let columns: Vec<String> = sqlx::query_scalar(
        "select column_name::text from information_schema.columns
         where table_schema = 'platform' and table_name = 'tenant' order by ordinal_position",
    )
    .fetch_all(&mut *tx)
    .await?;
    let columns: Vec<String> = columns
        .into_iter()
        .filter(|c| manifest["tenant_row"].get(c.as_str()).is_some())
        .map(|c| format!("\"{c}\""))
        .collect();
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "insert into platform.tenant ({cols}) select {cols} from jsonb_populate_record(null::platform.tenant, $1)
         on conflict (id) do nothing",
        cols = columns.join(", ")
    )))
    .bind(&manifest["tenant_row"])
    .execute(&mut *tx)
    .await?;
    let mut counts = BTreeMap::new();
    for t in &tables {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "delete from {} where tenant_id = $1",
            t.quoted()
        )))
        .bind(tenant)
        .execute(&mut *tx)
        .await?;
        let Some(rows) = data.remove(&t.name) else {
            continue;
        };
        // solo le colonne che il backup ha: quelle nate dopo prendono il loro valore predefinito
        let present: Vec<&String> = t
            .columns
            .iter()
            .filter(|c| rows.first().is_some_and(|r| r.get(c.as_str()).is_some()))
            .collect();
        let cols: Vec<String> = present.iter().map(|c| format!("\"{c}\"")).collect();
        let values: Vec<String> = present.iter().map(|c| format!("x.\"{c}\"")).collect();
        let overriding = if t.identity {
            "overriding system value"
        } else {
            ""
        };
        for chunk in rows.chunks(500) {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                "insert into {table} ({cols}) {overriding}
                 select {values} from jsonb_populate_recordset(null::{table}, $1) x",
                table = t.quoted(),
                cols = cols.join(", "),
                values = values.join(", "),
            )))
            .bind(Value::Array(chunk.to_vec()))
            .execute(&mut *tx)
            .await
            .map_err(|e| format!("{}: {e}", t.name))?;
        }
        counts.insert(t.name.clone(), rows.len());
    }
    // chi era stato chiuso fuori dopo il backup non rientra: accessi, link e chiavi si rifanno
    for sql in [
        "delete from sessions where user_id in (select id from account where tenant_id = $1)",
        "update auth_token set used_at = now() at time zone 'utc' where tenant_id = $1 and used_at is null",
        "update oauth_grant set revoked_at = now() at time zone 'utc' where tenant_id = $1 and revoked_at is null",
        "update api_key set revoked_at = now() at time zone 'utc' where tenant_id = $1 and revoked_at is null",
    ] {
        sqlx::query(sql).bind(tenant).execute(&mut *tx).await?;
    }
    drop(tx);
    let mut written = Vec::new();
    let result: Result<(), Error> = async {
        for (path, bytes) in files {
            if originals[&path].as_ref() == Some(&bytes) {
                continue;
            }
            written.push(path.clone());
            laravel::storage::put(&path, bytes)
                .await
                .map_err(|e| e.to_string())?;
        }
        owner.commit().await?;
        Ok(())
    }
    .await;
    if let Err(error) = result {
        let mut failed = Vec::new();
        for path in written.into_iter().rev() {
            let undo = match originals.remove(&path).flatten() {
                Some(old) => laravel::storage::put(&path, old).await,
                None => laravel::storage::delete(&path).await,
            };
            if undo.is_err() {
                failed.push(path);
            }
        }
        if !failed.is_empty() {
            return Err(format!("{error}, recupero dei file non riuscito per {failed:?}").into());
        }
        return Err(error);
    }
    Ok(counts)
}

/// I file dell'ente sul disco di Laravel (`files.rs`).
async fn tenant_files(tenant: Uuid) -> Result<Vec<String>, Error> {
    use laravel::stream::TryStreamExt;
    let listed = laravel::storage::all_files(&format!("enti/{tenant}"))
        .map_err(|e| e.to_string())?
        .try_collect::<Vec<String>>()
        .await;
    match listed {
        Ok(files) => Ok(files),
        // un ente senza file non ha la sua cartella
        Err(e) if e.is::<laravel::storage::NotFound>() => Ok(vec![]),
        Err(e) => Err(e.to_string().into()),
    }
}

/// Impronta del contenuto dell'ente: righe e md5 per tabella, per confrontare due momenti.
pub async fn fingerprint(tenant: Uuid) -> Result<BTreeMap<String, (i64, String)>, Error> {
    let mut owner = crate::sql::owner()?.begin().await?;
    let mut tx = owner.native().await?;
    as_tenant(&mut tx, tenant).await?;
    let tables = catalog(&mut tx).await?;
    let mut out = BTreeMap::new();
    for t in &tables {
        let (n, md5): (i64, Option<String>) = sqlx::query_as(sqlx::AssertSqlSafe(format!(
            "select count(*), md5(string_agg(to_jsonb(r)::text, '|' order by to_jsonb(r)::text))
             from {} r where r.tenant_id = $1",
            t.quoted()
        )))
        .bind(tenant)
        .fetch_one(&mut *tx)
        .await?;
        if n > 0 {
            out.insert(t.name.clone(), (n, md5.unwrap_or_default()));
        }
    }
    drop(tx);
    owner.rollback().await?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn copia_verificata_e_rotazione_per_ente() {
        let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        let key = MasterKey::from_base64("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=").unwrap();
        let today = "2026-03-02".parse().unwrap();
        let path = dir.join("ente-2026-03-02.zip.enc");
        let body = b"anagrafica sintetica";
        publish(&path, &key, body).unwrap();
        let mut bytes = fs::read(&path).unwrap();
        assert!(!bytes.windows(body.len()).any(|w| w == body));
        assert_eq!(unseal(&key, &bytes).unwrap(), body);
        *bytes.last_mut().unwrap() ^= 1;
        assert!(unseal(&key, &bytes).is_err());
        assert!(unseal(&key, body).is_err());
        for name in [
            "ente-2026-01-01.zip.enc",
            "ente-b-2026-01-01.zip.enc",
            "ente-2026-01-01.zip",
            "altro-2026-01-01.zip.enc",
        ] {
            fs::write(dir.join(name), b"").unwrap();
        }
        assert!(publish(&dir.join("assente/file"), &key, body).is_err());
        assert_eq!(rotate(&dir, "ente", today, 0).unwrap(), 1);
        assert!(path.exists() && !dir.join("ente-2026-01-01.zip.enc").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}

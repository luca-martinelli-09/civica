//! Backup e ripristino di un singolo ente (piano F14). Il backup è un archivio ZIP con un file JSON
//! Lines per tabella: tutte le righe dell'ente, segreti e dati cifrati compresi (la chiave dell'ente
//! viaggia cifrata con la chiave della piattaforma, `platform.tenant_key`), più le righe della
//! piattaforma che lo riguardano. Il ripristino riporta l'ente esattamente a quel momento senza
//! toccare gli altri: in una transazione cancella le righe dell'ente e reinserisce quelle del backup
//! con `session_replication_role = replica`, che solo in quella sessione spegne trigger e chiavi
//! esterne: niente audit, eventi o webhook (il ripristino non è un'attività dell'ente), nessun ordine
//! fra le tabelle e nessun blocco sulle tabelle degli altri enti. Si esegue con l'utente
//! proprietario del database (connessione `owner` di Laravel), che ha il permesso su quel parametro
//! (`db/init/00-ruoli.sql`); comandi `tenant-backup` e `tenant-restore`.

use std::collections::BTreeMap;
use std::io::{Read, Write};

use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

/// Righe di passaggio che non si ripristinano: webhook da accodare, stati dei login esterni.
const SKIP: &[&str] = &["platform.webhook_pending", "platform.sso_state"];

type Error = Box<dyn std::error::Error + Send + Sync>;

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
                "files": files.len()}),
    )?;
    drop(tx);
    owner.commit().await?;
    Ok((zip.finish()?.into_inner(), counts))
}

/// Ripristina l'ente dal backup; restituisce le righe reinserite per tabella.
pub async fn restore(bytes: &[u8]) -> Result<BTreeMap<String, usize>, Error> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    let mut read = |name: &str| -> Result<Option<String>, Error> {
        match archive.by_name(name) {
            Ok(mut f) => {
                let mut s = String::new();
                f.read_to_string(&mut s)?;
                Ok(Some(s))
            }
            Err(zip::result::ZipError::FileNotFound) => Ok(None),
            Err(e) => Err(e.into()),
        }
    };
    let manifest: Value =
        serde_json::from_str(&read("manifest.json")?.ok_or("manca manifest.json")?)?;
    // prima di scrivere qualsiasi cosa: i file vecchi (istanti con fuso, intervalli) non si leggono
    if manifest["format"] != crate::support::EXPORT_FORMAT {
        return Err(crate::error::AppError::BackupFormatObsolete.into());
    }
    let tenant: Uuid = serde_json::from_value(manifest["tenant"].clone())?;
    let mut owner = crate::sql::owner()?.begin().await?;
    let mut tx = owner.native().await?;
    as_tenant(&mut tx, tenant).await?;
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
    let tables = catalog(&mut tx).await?;
    let mut counts = BTreeMap::new();
    for t in &tables {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "delete from {} where tenant_id = $1",
            t.quoted()
        )))
        .bind(tenant)
        .execute(&mut *tx)
        .await?;
        let Some(text) = read(&format!("{}.jsonl", t.name))? else {
            continue;
        };
        let rows = text
            .lines()
            .filter(|l| !l.is_empty())
            .map(serde_json::from_str)
            .collect::<Result<Vec<Value>, _>>()?;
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
    drop(read);
    // i file dell'ente, così come erano sul disco
    let names: Vec<String> = archive
        .file_names()
        .filter_map(|n| n.ok().map(|n| n.into_owned()))
        .filter(|n| n.starts_with(&format!("files/enti/{tenant}/")))
        .collect();
    for name in names {
        let mut bytes = Vec::new();
        archive.by_name(&name)?.read_to_end(&mut bytes)?;
        laravel::storage::put(&name["files/".len()..], bytes)
            .await
            .map_err(|e| e.to_string())?;
    }
    drop(tx);
    owner.commit().await?;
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

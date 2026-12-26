//! I comandi della console oltre a quelli di Laravel (`migrate`, `route:list`…).

use laravel::console::{Console, command};

use crate::sql::Fetch as _;
use crate::{auth, backup, tenancy};

fn env(name: &str) -> laravel::Result<String> {
    std::env::var(name)
        .map_err(|_| laravel::Error::msg(format!("variabile d'ambiente {name} mancante")))
}

fn fail(e: impl std::fmt::Display) -> laravel::Error {
    laravel::Error::msg(e.to_string())
}

/// Stampa il contratto OpenAPI (web/src/lib/api/openapi.json).
#[command("openapi")]
pub async fn openapi(console: &mut Console) -> laravel::Result<()> {
    console.line(crate::openapi().to_pretty_json().map_err(fail)?);
    Ok(())
}

/// Un operatore della console della piattaforma, con la password in OPERATOR_PASSWORD. Un nuovo
/// operatore attiva la verifica in due passaggi al primo accesso. Rilanciato per un operatore che
/// c'è già, cambia nome e password, lo riattiva e chiude le sue sessioni, ma la verifica resta.
#[command("operator-add")]
pub async fn operator_add(
    email: String,
    name: String,
    /// Toglie la verifica in due passaggi e le passkey (telefono e codici di recupero persi):
    /// al prossimo accesso la riattiva.
    #[arg(long)]
    reset_2fa: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let password = env("OPERATOR_PASSWORD")?;
    if password.chars().count() < 12 {
        return Err(fail("la password dell'operatore vuole almeno 12 caratteri"));
    }
    // gli operatori li scrive solo il proprietario
    // SQL: `platform.operator` è della piattaforma (connessione del proprietario), `upsert` per email
    crate::sql::owner()?
        .query(
            "insert into platform.operator (email, name, password_hash) values (lower($1), $2, $3)
             on conflict (email) do update set name = excluded.name, password_hash = excluded.password_hash, active = true",
        )
        .bind(email.trim())
        .bind(name.trim())
        .bind(auth::hash_password(&password).await?)
        .exec()
        .await?;
    if reset_2fa {
        // SQL: tabella della piattaforma, connessione del proprietario
        crate::sql::owner()?
            .query(
                "update platform.operator set totp_secret_enc = null, totp_confirmed_at = null,
                     totp_last_step = null, recovery_code_hashes = '[]'
                 where email = lower($1)",
            )
            .bind(email.trim())
            .exec()
            .await?;
        // SQL: come sotto
        crate::sql::owner()?
            .query(
                "delete from platform.operator_passkey
                 where operator_id = (select id from platform.operator where email = lower($1))",
            )
            .bind(email.trim())
            .exec()
            .await?;
        console.info("verifica in due passaggi tolta: va riattivata al prossimo accesso");
    }
    // la password è cambiata: chi era entrato con quella di prima esce
    // SQL: tabella della piattaforma, connessione del proprietario, sottoquery per email
    crate::sql::owner()?
        .query(
            "delete from platform.operator_session
             where operator_id = (select id from platform.operator where email = lower($1))",
        )
        .bind(email.trim())
        .exec()
        .await?;
    console.info("operatore pronto");
    Ok(())
}

/// Tutte le righe di un ente in un archivio.
#[command("tenant-backup")]
pub async fn tenant_backup(
    slug: String,
    file: String,
    console: &mut Console,
) -> laravel::Result<()> {
    // SQL: tabella della piattaforma, connessione del proprietario
    let tenant: uuid::Uuid = crate::sql::owner()?
        .query("select id from platform.tenant where slug = $1")
        .bind(&slug)
        .scalar_optional()
        .await?
        .ok_or_else(|| fail("ente sconosciuto"))?;
    let started = std::time::Instant::now();
    let (bytes, counts) = backup::dump(tenant).await.map_err(fail)?;
    let size = backup::publish(
        file.as_ref(),
        &crate::crypto::MasterKey::from_env().map_err(fail)?,
        &bytes,
    )
    .map_err(fail)?;
    console.info(format!(
        "backup di {slug} in {file}: {} tabelle, {} righe, {} byte, {:.1} secondi",
        counts.len(),
        counts.values().sum::<usize>(),
        size,
        started.elapsed().as_secs_f64()
    ));
    Ok(())
}

/// Un archivio per ogni ente (o per quelli il cui indirizzo comincia col prefisso),
/// `<ente>-<data>.zip.enc`, e via gli archivi più vecchi dei giorni da tenere. Lo lancia lo scheduler
/// ogni notte se c'è `BACKUP_DIR` (schedule.rs); la cartella va copiata fuori sede (montata in rete
/// o sincronizzata dopo il comando).
#[command("backup-all")]
pub async fn backup_all(
    dir: String,
    #[arg(default_value_t = 14)] keep: u32,
    #[arg(default_value = "")] prefix: String,
    console: &mut Console,
) -> laravel::Result<u8> {
    std::fs::create_dir_all(&dir).map_err(fail)?;
    // SQL: tabella della piattaforma, connessione del proprietario
    let tenants: Vec<(uuid::Uuid, String)> = crate::sql::owner()?
        .query("select id, slug from platform.tenant where starts_with(slug, $1) order by slug")
        .bind(&prefix)
        .all()
        .await?;
    let today = tenancy::today_offline();
    let started = std::time::Instant::now();
    let mut failed = 0;
    let key = crate::crypto::MasterKey::from_env().map_err(fail)?;
    let mut removed = 0;
    let dir_path = std::path::Path::new(&dir);
    for (id, slug) in &tenants {
        let path = dir_path.join(format!("{slug}-{today}.zip.enc"));
        match backup::dump(*id)
            .await
            .and_then(|(bytes, _)| backup::publish(&path, &key, &bytes))
        {
            Ok(_) => removed += backup::rotate(dir_path, slug, today, keep).map_err(fail)?,
            Err(e) => {
                failed += 1;
                tracing::error!(slug, error = %e, "backup dell'ente non riuscito");
            }
        }
    }
    console.info(format!(
        "backup notturno in {dir}: {} enti, {failed} falliti, {removed} rimossi, {:.1} secondi",
        tenants.len(),
        started.elapsed().as_secs_f64()
    ));
    if failed > 0 {
        console.error(format!("{failed} backup non riusciti"));
        return Ok(1);
    }
    Ok(0)
}

/// Converte in richieste OData le esportazioni salvate col codice di un elenco, in ogni ente; si può
/// rilanciare. Per tornare indietro: `docs/laravel-migration.md`, «Esportazioni».
#[command("exports:to-queries")]
pub async fn exports_to_queries(console: &mut Console) -> laravel::Result<()> {
    // SQL: tabella della piattaforma, connessione del proprietario
    let tenants: Vec<(uuid::Uuid, String)> = crate::sql::owner()?
        .query("select id, slug from platform.tenant order by slug")
        .all()
        .await?;
    for (id, slug) in tenants {
        let (done, left) = tenancy::run(id, crate::actions::exports::to_queries).await?;
        if done + left.len() > 0 {
            console.info(format!("{slug}: {done} convertite, {} no", left.len()));
        }
        for (name, why) in left {
            console.line(format!("  {name}: {why}"));
        }
    }
    Ok(())
}

/// Crea in ogni ente le liste predefinite che mancano (`actions::tenant_defaults`), nella sua
/// lingua: per gli enti nati prima che si creassero alla registrazione. Si può rilanciare.
#[command("tenants:defaults")]
pub async fn tenants_defaults(console: &mut Console) -> laravel::Result<()> {
    // SQL: tabella della piattaforma, connessione del proprietario
    let tenants: Vec<(uuid::Uuid, String, String)> = crate::sql::owner()?
        .query("select id, slug, default_locale from platform.tenant order by slug")
        .all()
        .await?;
    for (id, slug, locale) in &tenants {
        crate::seed::in_tenant(*id, async || {
            crate::actions::tenant_defaults::create(locale).await?;
            Ok(())
        })
        .await?;
        console.info(format!("{slug}: liste predefinite a posto"));
    }
    Ok(())
}

/// Riporta l'ente del backup a quel momento, senza toccare gli altri.
#[command("tenant-restore")]
pub async fn tenant_restore(
    file: String,
    #[arg(long)] allow_plaintext: bool,
    console: &mut Console,
) -> laravel::Result<()> {
    let bytes = std::fs::read(&file).map_err(fail)?;
    let started = std::time::Instant::now();
    let bytes = if allow_plaintext && bytes.starts_with(b"PK") {
        bytes
    } else {
        backup::unseal(&crate::crypto::MasterKey::from_env().map_err(fail)?, &bytes)
            .map_err(fail)?
    };
    let counts = backup::restore(&bytes).await.map_err(fail)?;
    console.info(format!(
        "ripristino da {file}: {} tabelle, {} righe, {:.1} secondi",
        counts.len(),
        counts.values().sum::<usize>(),
        started.elapsed().as_secs_f64()
    ));
    Ok(())
}

/// Una tantum, per i database nati prima dei file su disco: copia sul disco di Laravel (cifrati,
/// `files.rs`) i contenuti rimasti nelle vecchie colonne `bytea` e ne scrive il percorso. Non
/// toglie nulla: le vecchie colonne restano finché non le si leva a mano.
#[command("files:from-database")]
pub async fn files_from_database(console: &mut Console) -> laravel::Result<()> {
    use laravel::db::{self, col};
    // tabella, chiave, vecchia colonna, tipo di file
    const OLD: &[(&str, &str, &str, &str)] = &[
        ("export_run", "id", "data", "esportazioni"),
        ("import_run", "id", "data", "import"),
        ("brand_asset", "sha256", "content_bytes", "immagini"),
    ];
    let tenants: Vec<uuid::Uuid> = db::table("platform.tenant").pluck("id").await?;
    for (table, key, column, kind) in OLD {
        let present = db::table("information_schema.columns")
            .filter(
                col("table_schema").eq("public")
                    & col("table_name").eq(*table)
                    & col("column_name").eq(*column),
            )
            .exists()
            .await?;
        if !present {
            continue;
        }
        let mut moved = 0;
        for tenant in &tenants {
            moved += tenancy::run(*tenant, async || -> laravel::Result<usize> {
                // SQL: tabella, chiave e colonna variabili, chiave letta come testo (uuid o sha256)
                let rows: Vec<(String, Vec<u8>)> = crate::sql::query_built(&format!(
                    "select {key}::text, {column} from {table} where path is null and {column} is not null"
                ))
                .all()
                .await?;
                for (id, bytes) in &rows {
                    let path = crate::files::put(*tenant, kind, bytes)
                        .await
                        .map_err(|e| laravel::Error::msg(e.to_string()))?;
                    // SQL: come sopra, tabella e chiave variabili
                    crate::sql::query_built(&format!(
                        "update {table} set path = $2 where {key}::text = $1"
                    ))
                        .bind(id)
                        .bind(path)
                        .exec()
                        .await?;
                }
                Ok(rows.len())
            })
            .await?;
        }
        console.line(format!("{table}: {moved} file sul disco"));
    }
    Ok(())
}

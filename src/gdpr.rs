//! Esportazione completa dell'ente in formato aperto (GDPR, portabilità; analisi §13): un file ZIP
//! con un file JSON Lines per ogni tabella dei dati dell'ente, letto con la RLS dell'ente, e un
//! `manifest.json` con conteggi e colonne escluse. Restano fuori sessioni e token, segreti e dati
//! cifrati con la chiave dell'ente (password, IBAN, segnalazioni), che senza la chiave non servono.
//! Funziona anche in sola lettura.

use crate::sql::Fetch as _;
use std::io::Write;

use axum::http::header;
use axum::response::{IntoResponse, Response};
use laravel::db::{self, col, values};
use laravel::model::update;
use serde_json::{Value, json};

use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::{Person, PersonDocument, PersonDocumentFile, PersonMerge, Sex};
use crate::permissions::DATA_EXPORT;

/// Tabelle che non sono dati dell'ente ma meccanismi d'accesso.
const SKIP_TABLES: &[&str] = &["unsubscribe_token"];

/// Colonne segrete o cifrate: non escono mai.
const SKIP_COLUMNS: &[&str] = &[
    "password_hash",
    "totp_secret_enc",
    "token_hash",
    "secret",
    "iban_enc",
    "body_enc",
    "headers_enc",
    "handoff_hash",
    "key_enc",
];

/// Le righe della piattaforma che riguardano l'ente.
const PLATFORM: &[(&str, &str)] = &[
    (
        "platform_support_access",
        "select to_jsonb(s) - 'handoff_hash' from platform.support_access s where s.tenant_id = $1",
    ),
    (
        "platform_tenant_domain",
        "select to_jsonb(d) from platform.tenant_domain d where d.tenant_id = $1",
    ),
];

/// Tutti i dati dell'ente in un ZIP di file JSON Lines. Permesso `data.export`.
#[utoipa::path(get, path = "/tenant-export", tag = "structure", security(("session" = [])),
    responses((status = 200, description = "ZIP", content_type = "application/zip")))]
pub async fn export(current: CurrentAccount) -> Result<Response, AppError> {
    current.require(DATA_EXPORT).await?;
    // SQL: catalogo del database (`information_schema`, nomi `sql_identifier` portati a testo)
    let tables: Vec<String> = crate::sql::query(
        "select c.table_name::text from information_schema.columns c
         join information_schema.tables t on t.table_schema = c.table_schema and t.table_name = c.table_name
         where c.table_schema = 'public' and c.column_name = 'tenant_id' and t.table_type = 'BASE TABLE'
         order by 1",
    ).scalar_all()
    .await?;
    let skip: Vec<String> = SKIP_COLUMNS.iter().map(|c| (*c).to_owned()).collect();
    let internal = |e: std::io::Error| AppError::Internal(e.to_string());
    let zipped = |e: zip::result::ZipError| AppError::Internal(e.to_string());
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    let mut counts = serde_json::Map::new();
    let mut excluded = serde_json::Map::new();
    for table in tables.iter().filter(|t| !SKIP_TABLES.contains(&t.as_str())) {
        // SQL: catalogo del database, come sopra
        let cut: Vec<String> = crate::sql::query(
            "select column_name::text from information_schema.columns
             where table_schema = 'public' and table_name = $1 and column_name = any($2)
               and data_type <> 'boolean'",
        )
        .bind(table)
        .bind(&skip)
        .scalar_all()
        .await?;
        // il nome viene dal catalogo del database, non dalla richiesta
        // SQL: ogni riga come jsonb (`to_jsonb`) senza le colonne escluse
        let rows: Vec<Value> = crate::sql::query_built(&format!(
            "select to_jsonb(r) - $1::text[] - 'tenant_id' from public.\"{table}\" r"
        ))
        .bind(&cut)
        .scalar_all()
        .await?;
        zip.start_file(format!("{table}.jsonl"), options)
            .map_err(zipped)?;
        for row in &rows {
            serde_json::to_writer(&mut zip, row).map_err(|e| AppError::Internal(e.to_string()))?;
            zip.write_all(b"\n").map_err(internal)?;
        }
        counts.insert(table.clone(), json!(rows.len()));
        if !cut.is_empty() {
            excluded.insert(table.clone(), json!(cut));
        }
    }
    for (name, sql) in PLATFORM {
        // SQL: righe della piattaforma come jsonb (`to_jsonb`)
        let rows: Vec<Value> = crate::sql::query_built(sql)
            .bind(current.tenant.id)
            .scalar_all()
            .await?;
        zip.start_file(format!("{name}.jsonl"), options)
            .map_err(zipped)?;
        for row in &rows {
            serde_json::to_writer(&mut zip, row).map_err(|e| AppError::Internal(e.to_string()))?;
            zip.write_all(b"\n").map_err(internal)?;
        }
        counts.insert((*name).to_owned(), json!(rows.len()));
    }
    zip.start_file("manifest.json", options).map_err(zipped)?;
    serde_json::to_writer_pretty(
        &mut zip,
        &json!({
            "tenant": current.tenant.slug,
            "name": current.tenant.name,
            "exported_at": chrono::Utc::now(),
            "format": "JSON Lines, un file per tabella; date ISO 8601, importi in centesimi",
            "rows": counts,
            "excluded_columns": excluded,
            "excluded_tables": SKIP_TABLES,
        }),
    )
    .map_err(|e| AppError::Internal(e.to_string()))?;
    let bytes = zip.finish().map_err(zipped)?.into_inner();
    exported(current.id, "tenant", current.tenant.id).await?;
    let name = format!(
        "{}-{}.zip",
        current.tenant.slug,
        crate::tenancy::today_offline()
    );
    Ok((
        [
            (header::CONTENT_TYPE, "application/zip".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        bytes,
    )
        .into_response())
}

// ───────────────────────── Per persona ─────────────────────────

/// L'esportazione resta nel registro.
async fn exported(account: uuid::Uuid, entity: &str, id: uuid::Uuid) -> Result<(), AppError> {
    db::table("audit_log")
        .insert(values! {
            account_id: account,
            action: "export",
            entity: entity,
            entity_id: id,
        })
        .await?;
    Ok(())
}

/// Le colonne che puntano a una persona, dal catalogo: (tabella, colonna).
async fn person_links() -> Result<Vec<(String, String)>, AppError> {
    // SQL: catalogo di PostgreSQL (`pg_constraint`, `pg_attribute`)
    Ok(crate::sql::query(
        "select c.relname::text, a.attname::text
         from pg_constraint k join pg_class c on c.oid = k.conrelid
         join pg_attribute a on a.attrelid = k.conrelid and a.attnum = any(k.conkey) and a.attname <> 'tenant_id'
         where k.contype = 'f' and k.confrelid = 'public.person'::regclass
         order by 1, 2",
    ).all()
    .await?)
}

/// Tutti i dati di una persona in un file JSON (diritto di accesso e portabilità): la scheda e ogni
/// riga che la nomina, tabella per tabella, senza segreti e dati cifrati. Permesso `data.export`.
#[utoipa::path(get, path = "/persons/{person}/data-export", tag = "persons", params(("person" = uuid::Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "JSON", content_type = "application/json"), (status = 404, body = crate::error::ErrorBody)))]
pub async fn export_person(
    current: CurrentAccount,
    axum::extract::Path(id): axum::extract::Path<uuid::Uuid>,
) -> Result<Response, AppError> {
    current.require(DATA_EXPORT).await?;
    let skip: Vec<String> = SKIP_COLUMNS.iter().map(|c| (*c).to_owned()).collect();
    // SQL: la scheda come jsonb (`to_jsonb`) senza le colonne escluse
    let person: Value = crate::sql::query(
        "select to_jsonb(p) - $2::text[] - 'tenant_id' - 'custom_special_enc' from person p where p.id = $1",
    )
    .bind(id)
    .bind(&skip).scalar_optional()
    .await?
    .ok_or(AppError::NotFound)?;
    let mut related = serde_json::Map::new();
    for (table, column) in person_links().await? {
        if SKIP_TABLES.contains(&table.as_str()) {
            continue;
        }
        // tabella e colonna vengono dal catalogo del database, non dalla richiesta
        // SQL: ogni riga come jsonb (`to_jsonb`) senza le colonne escluse
        let rows: Vec<Value> = crate::sql::query_built(&format!(
            "select to_jsonb(r) - $2::text[] - 'tenant_id' from public.\"{table}\" r where r.\"{column}\" = $1"
        ))
        .bind(id)
        .bind(&skip).scalar_all()
        .await?;
        if !rows.is_empty() {
            related.insert(format!("{table}.{column}"), json!(rows));
        }
    }
    exported(current.id, "person", id).await?;
    let body = serde_json::to_vec_pretty(&json!({
        "exported_at": chrono::Utc::now(),
        "tenant": current.tenant.name,
        "person": person,
        "related": related,
        "note": "Righe che nominano la persona, per tabella e colonna; esclusi segreti e dati cifrati."
    }))
    .map_err(|e| AppError::Internal(e.to_string()))?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/json".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"dati-persona-{id}.json\""),
            ),
        ],
        body,
    )
        .into_response())
}

#[derive(serde::Deserialize, utoipa::ToSchema)]
pub struct AnonymizeInput {
    /// Nome e cognome della persona, riscritti per conferma.
    pub confirm_name: String,
}

#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct AnonymizeReport {
    /// Righe cancellate per tabella (documenti, note, messaggi…).
    pub deleted: std::collections::BTreeMap<String, u64>,
    /// Righe conservate per obbligo di legge (ricevute, pagamenti, libro soci…), per tabella.
    pub retained: std::collections::BTreeMap<String, i64>,
}

/// Dati della persona che si cancellano; il resto (contabilità, libro soci, iscrizioni, presenze)
/// resta per gli obblighi di conservazione, legato alla scheda anonima.
const ERASE: &[(&str, &str)] = &[
    ("person_document", "person_id"),
    ("person_note", "person_id"),
    ("message", "person_id"),
    ("unsubscribe_token", "person_id"),
    ("notification_preference", "person_id"),
    ("person_not_duplicate", "person_id"),
    ("person_not_duplicate", "other_person_id"),
    ("payee_bank_account", "person_id"),
];

/// Anonimizza una persona (diritto alla cancellazione compatibile con gli obblighi contabili):
/// la scheda perde nome, codice fiscale, nascita, recapiti, indirizzo e campi personalizzati;
/// documenti, note, messaggi e preferenze si cancellano; l'account si disattiva. Non si torna
/// indietro. Permesso `person.erase`.
#[utoipa::path(post, path = "/persons/{person}/anonymize", tag = "persons", params(("person" = uuid::Uuid, Path)),
    request_body = AnonymizeInput, security(("session" = [])),
    responses((status = 200, body = AnonymizeReport), (status = 400, body = crate::error::ErrorBody), (status = 404, body = crate::error::ErrorBody)))]
pub async fn anonymize_person(
    current: CurrentAccount,
    axum::extract::Path(id): axum::extract::Path<uuid::Uuid>,
    axum::Json(input): axum::Json<AnonymizeInput>,
) -> Result<axum::Json<AnonymizeReport>, AppError> {
    current.require(crate::permissions::PERSON_ERASE).await?;
    let person = Person::query()
        .filter(Person::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let name = format!("{} {}", person.first_name, person.last_name);
    let normalize = |s: &str| {
        s.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    };
    if normalize(&input.confirm_name) != normalize(&name) {
        return Err(AppError::EraseNotConfirmed);
    }
    let report = anonymize(id, Some(current.id)).await?;
    Ok(axum::Json(report))
}

/// Il cuore dell'anonimizzazione, nella transazione di chi chiama: dalla richiesta della persona
/// (`by` è chi la esegue) o dal cestino dopo i giorni di conservazione (`by` vuoto).
pub(crate) async fn anonymize(
    id: uuid::Uuid,
    by: Option<uuid::Uuid>,
) -> Result<AnonymizeReport, AppError> {
    // i file dei suoi documenti escono anche dal disco, a transazione confermata
    let documents = PersonDocument::query()
        .filter(PersonDocument::person_id.eq(id))
        .select_column(PersonDocument::id);
    let files = PersonDocumentFile::query()
        .filter(PersonDocumentFile::person_document_id.is_in(documents))
        .pluck(PersonDocumentFile::path)
        .await?;
    for path in files {
        crate::files::forget(path).await?;
    }
    let mut deleted = std::collections::BTreeMap::new();
    for (table, column) in ERASE {
        let n = db::table(*table)
            .filter(col(*column).eq(id))
            .delete()
            .await?;
        if n > 0 {
            *deleted.entry((*table).to_owned()).or_insert(0) += n;
        }
    }
    let short = &id.simple().to_string()[..8];
    update!(Person::query().filter(Person::id.eq(id)) {
        first_name: "Persona",
        last_name: format!("anonima {short}"),
        birth_date: None::<laravel::time::civil::Date>,
        sex: None::<Sex>,
        tax_code: None::<String>,
        tax_code_status: "valid",
        birth_place: None::<String>,
        birth_country: None::<String>,
        citizenship: None::<String>,
        email: None::<String>,
        phone: None::<String>,
        street: None::<String>,
        postal_code: None::<String>,
        city: None::<String>,
        province: None::<String>,
        preferred_locale: None::<String>,
        custom: json!({}),
        custom_special_enc: None::<Vec<u8>>,
    })
    .await?;
    // l'account resta per i riferimenti, ma non entra più e non ha più l'indirizzo
    let accounts: Vec<uuid::Uuid> = db::table("account")
        .filter(col("person_id").eq(id))
        .pluck("id")
        .await?;
    // `totp_secret_enc` non è nel modello `Account`: si scrive con il query builder
    db::table("account")
        .filter(col("id").is_in(&accounts))
        .update(values! {
            email: db::raw!("'anonimo-' || id || '@anonimo.invalid'"),
            password_hash: None::<String>,
            totp_secret_enc: None::<Vec<u8>>,
            totp_enabled_at: None::<laravel::time::Timestamp>,
            status: "disabled",
        })
        .await?;
    // le sessioni di Laravel (`sessions.user_id`) e le credenziali dell'account
    for table in ["sessions", "account_passkey", "recovery_code", "auth_token"] {
        let column = if table == "sessions" {
            "user_id"
        } else {
            "account_id"
        };
        db::table(table)
            .filter(col(column).is_in(&accounts))
            .delete()
            .await?;
    }
    let mut retained = std::collections::BTreeMap::new();
    for (table, column) in person_links().await? {
        let n = i64::try_from(
            db::table(format!("public.{table}"))
                .filter(col(column.as_str()).eq(id))
                .count()
                .await?,
        )
        .unwrap_or(i64::MAX);
        if n > 0 && table != "account" {
            *retained.entry(table).or_insert(0) += n;
        }
    }
    // anche l'audit e le fusioni smettono di portare i suoi dati; resta il segno dell'anonimizzazione
    // SQL: funzione del database che toglie i dati della persona dall'audit
    crate::sql::query("select audit_forget_person($1)")
        .bind(id)
        .exec()
        .await?;
    update!(PersonMerge::query()
        .filter(PersonMerge::kept_person_id.eq(id) | PersonMerge::merged_person_id.eq(id)) {
        resolution: json!({}),
    })
    .await?;
    db::table("audit_log")
        .insert(values! {
            account_id: by,
            action: "update",
            entity: "person",
            entity_id: id,
            after: json!({"anonymized": true}),
        })
        .await?;
    Ok(AnonymizeReport { deleted, retained })
}

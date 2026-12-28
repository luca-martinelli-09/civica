//! Dati personali (GDPR) fuori dagli handler: le colonne e le tabelle che non escono mai, il
//! registro delle esportazioni, le tabelle che nominano una persona e l'anonimizzazione (anche dal
//! cestino dopo i giorni di conservazione).

use laravel::db::{self, col, values};
use laravel::model::update;
use serde_json::json;

use crate::actions::media::{self, Collection};
use crate::error::AppError;
use crate::models::{ContactLog, Person, PersonDocument, PersonMerge, Sex, Task};
use crate::sql::Fetch as _;

/// Tabelle che non sono dati dell'ente ma meccanismi d'accesso.
pub(crate) const SKIP_TABLES: &[&str] = &[
    "unsubscribe_token",
    "auth_token",
    "recovery_code",
    "account_passkey",
    "webauthn_challenge",
    "oauth_token",
    // le risposte tenute per ripetere una chiamata: possono portare un segreto mostrato una volta
    "mcp_call_key",
    // le stampe in blocco: durano un giorno, e i documenti ci sono già
    "document_bundle",
];

/// I messaggi possono contenere credenziali ancora valide, allegati o errori dei fornitori.
/// Anche per le future colonne del registro escono solo questi metadati.
pub(crate) const MESSAGE_METADATA: &[&str] = &[
    "id",
    "person_id",
    "template",
    "channel",
    "locale",
    "status",
    "queued_at",
    "sent_at",
    "source_type",
    "source_id",
    "attempts",
    "cancelled_at",
    "skip_reason",
];

/// Colonne segrete o cifrate: non escono mai.
pub(crate) const SKIP_COLUMNS: &[&str] = &[
    "password_hash",
    "custom_special_enc",
    "code_hash",
    "access_hash",
    "bot_hash",
    "challenge_hash",
    "authorization_hash",
    "totp_secret_enc",
    "token_hash",
    "secret",
    "iban_enc",
    "body_enc",
    "headers_enc",
    "handoff_hash",
    "key_enc",
    "payload_enc",
    "secret_enc",
];

/// L'esportazione resta nel registro.
pub(crate) async fn exported(
    account: uuid::Uuid,
    entity: &str,
    id: uuid::Uuid,
) -> Result<(), AppError> {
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
pub(crate) async fn person_links() -> Result<Vec<(String, String)>, AppError> {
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
    ("injury", "person_id"),
    ("announcement_recipient", "person_id"),
    ("family_signup_request", "person_id"),
    ("message", "person_id"),
    ("unsubscribe_token", "person_id"),
    ("notification_preference", "person_id"),
    ("notification_channel", "person_id"),
    ("data_review_request", "person_id"),
    ("person_not_duplicate", "person_id"),
    ("person_not_duplicate", "other_person_id"),
    ("payee_bank_account", "person_id"),
    ("contact_point", "person_id"),
    ("contact_log_party", "person_id"),
    ("task_assignee", "person_id"),
    ("task_contact", "person_id"),
];

/// Il cuore dell'anonimizzazione, nella transazione di chi chiama: dalla richiesta della persona
/// (`by` è chi la esegue) o dal cestino dopo i giorni di conservazione (`by` vuoto).
pub(crate) async fn anonymize(
    id: uuid::Uuid,
    by: Option<uuid::Uuid>,
) -> Result<AnonymizeReport, AppError> {
    let mut report = anonymize_card(id, by).await?;
    // SQL: CTE ricorsiva sulle schede doppie unite a questa, che tengono ancora i suoi dati
    let merged: Vec<uuid::Uuid> = crate::sql::query(
        "with recursive m as (
             select id from person where merged_into_person_id = $1
             union select p.id from person p join m on p.merged_into_person_id = m.id)
         select id from m",
    )
    .bind(id)
    .scalar_all()
    .await?;
    for card in merged {
        let AnonymizeReport { deleted, retained } = anonymize_card(card, by).await?;
        for (table, n) in deleted {
            *report.deleted.entry(table).or_insert(0) += n;
        }
        for (table, n) in retained {
            *report.retained.entry(table).or_insert(0) += n;
        }
    }
    Ok(report)
}

/// Una sola scheda: quella della persona o una doppia unita.
async fn anonymize_card(
    id: uuid::Uuid,
    by: Option<uuid::Uuid>,
) -> Result<AnonymizeReport, AppError> {
    // i file dei suoi documenti escono anche dal disco, a transazione confermata
    let documents: Vec<uuid::Uuid> = PersonDocument::query()
        .filter(PersonDocument::person_id.eq(id))
        .pluck(PersonDocument::id)
        .await?;
    for document in documents {
        media::clear(Collection::DocumentFile, document).await?;
    }
    media::clear(Collection::PartyPhoto, id).await?;
    // dati sanitari: gli infortuni escono con i loro allegati
    let injuries: Vec<uuid::Uuid> = db::table("injury")
        .filter(col("person_id").eq(id))
        .pluck("id")
        .await?;
    for injury in &injuries {
        media::clear(Collection::InjuryFiles, *injury).await?;
    }
    let short = &id.simple().to_string()[..8];
    // le citazioni `@Nome Cognome` nelle cose da fare seguono il nome anonimo (prima che la
    // scheda cambi, e prima di togliere i collegamenti che dicono quali cose la citano)
    // SQL: `replace` sul testo
    let mut rewritten: Vec<uuid::Uuid> = crate::sql::query(
        "update task t set title = replace(t.title, '@' || p.first_name || ' ' || p.last_name, '@Persona anonima ' || $2),
                           description = replace(t.description, '@' || p.first_name || ' ' || p.last_name, '@Persona anonima ' || $2)
         from person p
         where p.id = $1 and t.id in (select task_id from task_contact where person_id = $1)
         returning t.id",
    )
    .bind(id)
    .bind(short)
    .all::<(uuid::Uuid,)>()
    .await?
    .into_iter()
    .map(|(t,)| t)
    .collect();
    // i contatti registrati in cui compariva si cancellano se restano senza nessuno
    let logs: Vec<uuid::Uuid> = db::table("contact_log_party")
        .filter(col("person_id").eq(id))
        .pluck("contact_log_id")
        .await?;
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
    // chi ha chiuso le cose da fare e chi ha registrato i contatti è un collegamento alla persona
    update!(Task::query().filter(Task::closed_by_person_id.eq(id)) {
        closed_by_person_id: None::<uuid::Uuid>,
    })
    .await?;
    update!(ContactLog::query().filter(ContactLog::by_person_id.eq(id)) {
        by_person_id: None::<uuid::Uuid>,
    })
    .await?;
    // SQL: i contatti rimasti senza parti, tra quelli in cui compariva
    let orphans: Vec<uuid::Uuid> = crate::sql::query(
        "delete from contact_log l where l.id = any($1)
           and not exists (select 1 from contact_log_party p where p.contact_log_id = l.id)
         returning l.id",
    )
    .bind(logs)
    .all::<(uuid::Uuid,)>()
    .await?
    .into_iter()
    .map(|(l,)| l)
    .collect();
    if !orphans.is_empty() {
        *deleted.entry("contact_log".to_owned()).or_insert(0) += orphans.len() as u64;
    }
    rewritten.extend(orphans);
    // SQL: `jsonb_agg` delle righe delle modifiche in massa che non sono sue (persona o tessera)
    let bulk: Vec<uuid::Uuid> = crate::sql::query(
        "with mine as (select $1::text as id union select m.id::text from membership m where m.person_id = $1)
         update bulk_change b
         set items = coalesce((select jsonb_agg(i.item order by i.n)
                               from jsonb_array_elements(b.items) with ordinality i(item, n)
                               where i.item ->> 'id' not in (select id from mine)), '[]')
         where exists (select 1 from jsonb_array_elements(b.items) i where i ->> 'id' in (select id from mine))
         returning b.id",
    )
    .bind(id)
    .all::<(uuid::Uuid,)>()
    .await?
    .into_iter()
    .map(|(b,)| b)
    .collect();
    rewritten.extend(bulk);
    // le risposte e i nomi dei partecipanti delle sue prenotazioni
    db::table("booking")
        .filter(col("person_id").eq(id))
        .update(laravel::db::values! { answers: json!({}), attendees: json!([]) })
        .await?;
    rewritten.extend(injuries);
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
    crate::sql::query("select audit_forget_person($1, $2)")
        .bind(id)
        .bind(rewritten)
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

//! Documenti a scadenza (analisi M8): certificato medico, casellario, brevetti. Ogni tipo dice
//! se scade e con quanti giorni di anticipo avvisare; il semaforo (`ok`, `expiring`, `expired`)
//! guarda l'ultimo documento di ogni tipo della persona.

use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::NaiveDate;
use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{create, update};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::messages::{NewEmail, enqueue_email};
use crate::models::{DocumentStatus, PersonDocument as Document, PersonDocumentPolicy};
use crate::permissions::{PERSON_READ, STRUCTURE_MANAGE};
use crate::support::time::from_naive;

const NAME: &str = "coalesce(name_i18n ->> $1, name_i18n ->> 'it', (select value from jsonb_each_text(name_i18n) limit 1))";

/// Semaforo di un documento: scaduto, in scadenza entro il più lungo dei giorni di avviso (o 30),
/// altrimenti a posto. `d` è il documento, `t` il suo tipo.
pub(crate) const LIGHT: &str = "case when d.expires_on is null then 'ok'
         when d.expires_on < current_date then 'expired'
         when d.expires_on <= current_date + coalesce((select max(x) from unnest(t.reminder_days) x), 30) then 'expiring'
         else 'ok' end";

/// Il semaforo dei documenti di una persona (la colonna `person`): il peggiore fra l'ultimo
/// documento di ogni tipo attivo, `expired`, `expiring` o `ok`; null senza documenti.
pub(crate) fn light_of(person: &str) -> String {
    format!(
        "(select case max(case l when 'expired' then 2 when 'expiring' then 1 else 0 end)
                 when 2 then 'expired' when 1 then 'expiring' when 0 then 'ok' end
          from (select distinct on (d.document_type_id) {LIGHT} as l
                from person_document d join document_type t on t.tenant_id = d.tenant_id and t.id = d.document_type_id
                where d.person_id = {person} and t.active
                order by d.document_type_id, d.expires_on desc nulls last, d.created_at desc) x)"
    )
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct DocumentType {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub has_expiry: bool,
    /// `common` o `special` (dato sanitario: scadenza visibile, contenuto riservato).
    pub privacy_class: String,
    pub needs_verification: bool,
    pub reminder_days: Vec<i32>,
    pub active: bool,
}

/// Tipi di documento dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/document-types", tag = "persons", security(("session" = [])),
    responses((status = 200, body = Vec<DocumentType>)))]
pub async fn types(current: CurrentAccount) -> Result<Json<Vec<DocumentType>>, AppError> {
    current.require(PERSON_READ).await?;
    // SQL: `reminder_days` è un array di interi, che il query builder non legge
    let rows = crate::sql::query_built(&format!(
        "select id, code, {NAME} as name, has_expiry, privacy_class, needs_verification, reminder_days, active
         from document_type order by not active, 3"
    ))
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct DocumentTypeInput {
    pub code: String,
    pub name: String,
    pub has_expiry: bool,
    /// `common` o `special`.
    pub privacy_class: String,
    #[serde(default)]
    pub needs_verification: bool,
    /// Giorni di anticipo degli avvisi, fra 0 e 365.
    pub reminder_days: Vec<i32>,
    pub active: bool,
}

fn check_type(t: &DocumentTypeInput) -> Result<(String, String), AppError> {
    let code = t.code.trim().to_lowercase();
    let ok = code
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if !ok {
        return Err(AppError::CodeInvalid);
    }
    let name = t.name.trim();
    if name.is_empty() {
        return Err(AppError::NameRequired);
    }
    if !matches!(t.privacy_class.as_str(), "common" | "special")
        || t.reminder_days.iter().any(|d| !(0..=365).contains(d))
    {
        return Err(AppError::DocumentTypeInvalid);
    }
    Ok((code, name.to_owned()))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct DocumentSaved {
    pub id: Uuid,
}

/// Nuovo tipo di documento. Permesso `structure.manage`.
#[utoipa::path(post, path = "/document-types", tag = "persons", request_body = DocumentTypeInput,
    security(("session" = [])),
    responses((status = 201, body = DocumentSaved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`, `document.type_invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn create_type(
    current: CurrentAccount,
    Json(t): Json<DocumentTypeInput>,
) -> Result<(StatusCode, Json<DocumentSaved>), AppError> {
    let (code, name) = check_type(&t)?;
    current.require(STRUCTURE_MANAGE).await?;
    // SQL: `reminder_days` è un array di interi, che i modelli non scrivono
    let id = crate::sql::query(
        "insert into document_type (code, name_i18n, has_expiry, privacy_class, needs_verification, reminder_days, active)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5, $6, $7, $8) returning id",
    )
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(name)
    .bind(t.has_expiry)
    .bind(&t.privacy_class)
    .bind(t.needs_verification)
    .bind(&t.reminder_days)
    .bind(t.active).scalar_one()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        _ => e.into(),
    })?;
    Ok((StatusCode::CREATED, Json(DocumentSaved { id })))
}

/// Modifica un tipo di documento. Permesso `structure.manage`.
#[utoipa::path(put, path = "/document-types/{document_type}", tag = "persons", params(("document_type" = Uuid, Path)),
    request_body = DocumentTypeInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update_type(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(t): Json<DocumentTypeInput>,
) -> Result<StatusCode, AppError> {
    let (code, name) = check_type(&t)?;
    current.require(STRUCTURE_MANAGE).await?;
    // SQL: `reminder_days` è un array di interi; il nome si fonde nel jsonb
    let updated = crate::sql::query(
        "update document_type set code = $2, name_i18n = name_i18n || jsonb_build_object($3::text, $4::text),
                has_expiry = $5, privacy_class = $6, needs_verification = $7, reminder_days = $8, active = $9
         where id = $1",
    )
    .bind(id)
    .bind(code)
    .bind(&current.tenant.default_locale)
    .bind(name)
    .bind(t.has_expiry)
    .bind(&t.privacy_class)
    .bind(t.needs_verification)
    .bind(&t.reminder_days)
    .bind(t.active).exec()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        _ => e.into(),
    })?
    ;
    if updated == 0 {
        Err(AppError::NotFound)
    } else {
        Ok(StatusCode::NO_CONTENT)
    }
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PersonDocument {
    pub id: Uuid,
    pub document_type_id: Uuid,
    pub type_name: String,
    pub issued_on: Option<NaiveDate>,
    pub expires_on: Option<NaiveDate>,
    /// `uploaded`, `verified`, `rejected`.
    pub status: String,
    /// `ok`, `expiring`, `expired`.
    pub light: String,
    /// L'ultimo documento di questo tipo: quello che vale per il semaforo.
    pub current: bool,
    /// Nome del file caricato, se c'è.
    pub file_name: Option<String>,
    #[schema(value_type = serde_json::Value)]
    pub attrs: Value,
}

/// Documenti di una persona, i più recenti per primi. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/documents", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PersonDocument>)))]
pub async fn of_person(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<PersonDocument>>, AppError> {
    current
        .authorize(PersonDocumentPolicy::view_any, ())
        .await?;
    let rows = list(person, &current.tenant.default_locale).await?;
    Ok(Json(rows))
}

/// Documenti di una persona col semaforo: dal back-office o dal portale.
pub(crate) async fn list(person: Uuid, locale: &str) -> Result<Vec<PersonDocument>, AppError> {
    // SQL: funzione di finestra (`row_number`) per l'ultimo documento di ogni tipo
    Ok(crate::sql::query_built(&format!(
        "select d.id, d.document_type_id,
                coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name,
                d.issued_on, d.expires_on, d.status, {LIGHT} as light,
                row_number() over (partition by d.document_type_id
                                   order by d.expires_on desc nulls last, d.created_at desc) = 1 as current,
                d.attrs, (select f.file_name from person_document_file f where f.person_document_id = d.id) as file_name
         from person_document d join document_type t on t.tenant_id = d.tenant_id and t.id = d.document_type_id
         where d.person_id = $2
         order by 8 desc, d.expires_on desc nulls last, d.created_at desc"
    ))
    .bind(locale)
    .bind(person).all()
    .await?)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct DocumentInput {
    pub document_type_id: Uuid,
    pub issued_on: Option<NaiveDate>,
    pub expires_on: Option<NaiveDate>,
    /// Dati del tipo: sport, medico o centro, numero…
    #[schema(value_type = serde_json::Value)]
    #[serde(default)]
    pub attrs: Value,
}

async fn check_document(d: &DocumentInput) -> Result<Value, AppError> {
    if d.issued_on.zip(d.expires_on).is_some_and(|(i, e)| e < i) {
        return Err(AppError::DatesInvalid);
    }
    let has_expiry: bool = db::table("document_type")
        .filter(col("id").eq(d.document_type_id) & col("active").eq(true))
        .value("has_expiry")
        .await?
        .ok_or(AppError::NotFound)?;
    if has_expiry && d.expires_on.is_none() {
        return Err(AppError::ExpiryRequired);
    }
    // solo testi brevi nei dati del tipo
    match &d.attrs {
        Value::Null => Ok(json!({})),
        Value::Object(map)
            if map
                .values()
                .all(|v| v.as_str().is_some_and(|s| s.chars().count() <= 200)) =>
        {
            Ok(d.attrs.clone())
        }
        _ => Err(AppError::CustomValueInvalid),
    }
}

/// Registra un documento della persona. Permesso `person.write`.
#[utoipa::path(post, path = "/persons/{person}/documents", tag = "persons", params(("person" = Uuid, Path)),
    request_body = DocumentInput, security(("session" = [])),
    responses((status = 201, body = DocumentSaved),
              (status = 400, body = ErrorBody, description = "`document.expiry_required`, `structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn create(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
    Json(d): Json<DocumentInput>,
) -> Result<(StatusCode, Json<DocumentSaved>), AppError> {
    current.authorize(PersonDocumentPolicy::create, ()).await?;
    let id = insert(person, &d, current.id).await?;
    Ok((StatusCode::CREATED, Json(DocumentSaved { id })))
}

/// Registra un documento della persona, da verificare: dal back-office o dal portale.
pub(crate) async fn insert(
    person: Uuid,
    d: &DocumentInput,
    account: Uuid,
) -> Result<Uuid, AppError> {
    let attrs = check_document(d).await?;
    let id = create!(Document {
        person_id: person,
        document_type_id: d.document_type_id,
        issued_on: d.issued_on.map(from_naive),
        expires_on: d.expires_on.map(from_naive),
        attrs,
        uploaded_by_account_id: account,
    })
    .await
    .map_err(|e| match crate::sql::is_foreign_key_violation(&e) {
        true => AppError::NotFound,
        false => e.into(),
    })?
    .id;
    events::emit(
        "document.registered",
        "person_document",
        id,
        json!({"person_id": person}),
    )
    .await?;
    Ok(id)
}

/// Segna un documento come verificato dalla segreteria. Permesso `person.write`.
#[utoipa::path(post, path = "/documents/{document}/verify", tag = "persons", params(("document" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Verificato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn verify(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    let mut document = Document::find_or_fail(id).await?;
    current
        .authorize(PersonDocumentPolicy::update, &document)
        .await?;
    update!(document {
        status: DocumentStatus::Verified,
        verified_by_account_id: current.id,
        verified_at: laravel::now().timestamp(),
        rejection_reason: None::<String>,
    })
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Toglie un documento registrato per errore. Permesso `person.write`.
#[utoipa::path(delete, path = "/documents/{document}", tag = "persons", params(("document" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Tolto"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn remove(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    let document = Document::find_or_fail(id).await?;
    current
        .authorize(PersonDocumentPolicy::update, &document)
        .await?;
    document.delete().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ───────────────────────── Avvisi di scadenza ─────────────────────────

#[derive(sqlx::FromRow)]
struct Due {
    document_id: Uuid,
    days: i32,
    person_id: Uuid,
    person_name: String,
    type_name: String,
    expires_on: NaiveDate,
}

/// Avvisi del giorno, per ogni ente: a chi ha il documento in scadenza (se ha un'email) e ai
/// suoi tutori che ricevono le comunicazioni. Ogni avviso parte una volta sola. Restituisce
/// quanti documenti hanno avuto l'avviso.
pub async fn send_reminders() -> Result<usize, AppError> {
    let tenants: Vec<(Uuid, String, String)> = db::table("platform.tenant")
        .select(["id", "name", "default_locale"])
        .filter(col("status").eq("active"))
        .get()
        .await?;
    let mut sent = 0;
    for (tenant, tenant_name, locale) in tenants {
        let one = crate::tenancy::run(tenant, async || {
            // solo l'ultimo documento di ogni tipo: un certificato già rinnovato non va ricordato
            // SQL: scadenza fra i giorni d'avviso del tipo (`= any(reminder_days)`) e `not exists` correlati
            let due: Vec<Due> = crate::sql::query(
                "select d.id as document_id, (d.expires_on - current_date) as days, p.id as person_id,
                        p.first_name || ' ' || p.last_name as person_name,
                        coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name, d.expires_on
                 from person_document d
                 join document_type t on t.tenant_id = d.tenant_id and t.id = d.document_type_id
                 join person p on p.tenant_id = d.tenant_id and p.id = d.person_id
                 where t.active and d.expires_on is not null
                   and (d.expires_on - current_date) = any(t.reminder_days)
                   and p.deleted_at is null and p.merged_into_person_id is null and p.deceased_on is null
                   and not exists (select 1 from person_document n where n.tenant_id = d.tenant_id
                                   and n.person_id = d.person_id and n.document_type_id = d.document_type_id
                                   and n.expires_on > d.expires_on)
                   and not exists (select 1 from document_reminder r where r.person_document_id = d.id
                                   and r.days_before = d.expires_on - current_date)",
            )
            .bind(&locale).all()
            .await?;
            for d in due {
                // SQL: `union` della persona con i suoi tutori
                let recipients: Vec<(Uuid, String, String)> = crate::sql::query(
                    "select p.id, p.email, p.first_name from person p where p.id = $1 and p.email is not null
                     union
                     select g.id, g.email, g.first_name from guardianship gs
                     join person g on g.tenant_id = gs.tenant_id and g.id = gs.guardian_id
                     where gs.ward_id = $1 and gs.valid_to is null and gs.receives_communications and g.email is not null",
                )
                .bind(d.person_id).all()
                .await?;
                for (person_id, email, first_name) in recipients {
                    enqueue_email(
                        NewEmail {
                            person_id: Some(person_id),
                            recipient: &email,
                            template: "document-expiring",
                            locale: &locale,
                            payload: json!({
                                "name": first_name,
                                "person": d.person_name,
                                "document": d.type_name,
                                "date": d.expires_on.format("%d/%m/%Y").to_string(),
                                "tenant": tenant_name,
                            }),
                        },
                    )
                    .await?;
                }
                db::table("document_reminder")
                    .insert(values! {
                        person_document_id: d.document_id,
                        days_before: d.days,
                    })
                    .await?;
                sent += 1;
            }
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "avvisi dei documenti", one);
    }
    Ok(sent)
}

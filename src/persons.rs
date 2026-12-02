//! Persone dell'ente: elenco con ricerca, ordinamento e pagine; scheda, creazione e modifica con
//! il controllo del codice fiscale.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::pagination::{Page, PageQuery};
use crate::permissions::{PERSON_READ, PERSON_WRITE};
use crate::tax_code;

#[derive(Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PersonRow {
    /// Semaforo dei documenti a scadenza (`ok`, `expiring`, `expired`); solo nell'elenco.
    #[sqlx(default)]
    pub document_light: Option<String>,
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: Option<NaiveDate>,
    pub tax_code: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub city: Option<String>,
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PersonQuery {
    /// Cerca in nome, cognome, codice fiscale, email e telefono (anche "cognome nome").
    pub q: Option<String>,
    /// `last_name` (predefinito), `first_name`, `birth_date`, `city`; prefisso `-` per l'ordine inverso.
    pub sort: Option<String>,
}

/// Filtro dell'elenco: `$1` sono le parole cercate (`search_words`). Lo usa anche l'esportazione.
pub(crate) const LIST_FILTER: &str =
    "archived_at is null and deleted_at is null and merged_into_person_id is null and not exists (
    select 1 from unnest($1::text[]) w
    where not (first_name ilike w or last_name ilike w or coalesce(tax_code, '') ilike w
               or coalesce(email, '') ilike w or coalesce(phone, '') ilike w))";

/// Il testo dell'utente dentro un `like`: i caratteri jolly valgono come testo.
pub(crate) fn like_escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

/// Ogni parola deve comparire in uno dei campi: "rossi anna" trova Anna Rossi. I caratteri
/// jolly dell'utente valgono come testo.
pub(crate) fn search_words(q: Option<&str>) -> Vec<String> {
    q.unwrap_or_default()
        .split_whitespace()
        .map(|w| format!("%{}%", like_escape(w)))
        .collect()
}

/// Colonne ordinabili: solo da questo elenco, mai testo dell'utente nella query.
pub(crate) fn order_by(sort: Option<&str>) -> &'static str {
    match sort.unwrap_or("last_name") {
        "first_name" => "lower(first_name), lower(last_name)",
        "-first_name" => "lower(first_name) desc, lower(last_name) desc",
        "birth_date" => "birth_date nulls last, lower(last_name)",
        "-birth_date" => "birth_date desc nulls last, lower(last_name)",
        "city" => "lower(city) nulls last, lower(last_name)",
        "-city" => "lower(city) desc nulls last, lower(last_name)",
        "-last_name" => "lower(last_name) desc, lower(first_name) desc",
        _ => "lower(last_name), lower(first_name)",
    }
}

/// Elenco delle persone. Permesso `person.read`.
#[utoipa::path(get, path = "/persons", tag = "persons", params(PersonQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = Page<PersonRow>),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(query): Query<PersonQuery>,
    Query(page): Query<PageQuery>,
) -> Result<Json<Page<PersonRow>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let words = search_words(query.q.as_deref());
    let filter = LIST_FILTER;
    let total: i64 = sqlx::query_scalar(&format!("select count(*) from person where {filter}"))
        .bind(&words)
        .fetch_one(&mut *tx)
        .await?;
    let items = sqlx::query_as::<_, PersonRow>(&format!(
        "select id, first_name, last_name, birth_date, tax_code, email, phone, city, {} as document_light
         from person where {filter} order by {} limit $2 offset $3",
        crate::documents::light_of("person.id"),
        order_by(query.sort.as_deref())
    ))
    .bind(&words)
    .bind(page.limit())
    .bind(page.offset())
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(page.wrap(items, total)))
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, sqlx::Type, utoipa::ToSchema,
)]
#[sqlx(type_name = "text")]
pub enum Sex {
    F,
    M,
}

/// Dati della scheda, uguali in creazione e modifica. Testi vuoti = campo vuoto.
#[derive(Clone, Default, Deserialize, utoipa::ToSchema)]
pub struct PersonInput {
    pub first_name: String,
    pub last_name: String,
    pub birth_date: Option<NaiveDate>,
    /// Solo ai fini del codice fiscale.
    pub sex: Option<Sex>,
    /// Facoltativo (persone straniere). Se c'è, data di nascita e sesso mancanti si leggono da qui.
    pub tax_code: Option<String>,
    pub birth_place: Option<String>,
    /// Codici ISO 3166 a due lettere.
    pub birth_country: Option<String>,
    pub citizenship: Option<String>,
    pub email: Option<String>,
    /// Con o senza prefisso internazionale: senza, si intende italiano.
    pub phone: Option<String>,
    pub street: Option<String>,
    pub postal_code: Option<String>,
    pub city: Option<String>,
    pub province: Option<String>,
    pub country: Option<String>,
    pub preferred_locale: Option<String>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Person {
    pub id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub birth_date: Option<NaiveDate>,
    pub sex: Option<Sex>,
    pub tax_code: Option<String>,
    pub birth_place: Option<String>,
    pub birth_country: Option<String>,
    pub citizenship: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub street: Option<String>,
    pub postal_code: Option<String>,
    pub city: Option<String>,
    pub province: Option<String>,
    pub country: String,
    pub preferred_locale: Option<String>,
    pub created_at: DateTime<Utc>,
    /// Stato dell'account di accesso, se la persona ne ha uno (`invited`, `active`, `disabled`).
    pub account_status: Option<String>,
    /// Nel cestino da questo momento: ripristinabile per 30 giorni.
    pub deleted_at: Option<DateTime<Utc>>,
    /// `valid` o `to_verify` (codice importato che non supera il controllo, da sistemare).
    pub tax_code_status: String,
    /// Scheda doppia unita in quest'altra.
    pub merged_into_person_id: Option<Uuid>,
    pub deceased_on: Option<NaiveDate>,
    /// L'email rimbalza o è stata segnalata come spam: non riceve nulla finché non cambia.
    pub email_suppressed: bool,
}

const PERSON_COLUMNS: &str = "p.id, p.first_name, p.last_name, p.birth_date, p.sex, p.tax_code,
    p.birth_place, p.birth_country, p.citizenship, p.email, p.phone, p.street, p.postal_code,
    p.city, p.province, p.country, p.preferred_locale, p.created_at, a.status as account_status,
    p.deleted_at, p.tax_code_status, p.merged_into_person_id, p.deceased_on,
    exists (select 1 from platform.email_suppression s where s.email = lower(p.email) and s.suppressed)
        as email_suppressed";

fn clean(value: Option<String>) -> Option<String> {
    value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty())
}

/// Numero in formato internazionale E.164; senza prefisso si intende italiano.
pub(crate) fn normalize_phone(raw: &str) -> Option<String> {
    let mut phone: String = raw
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '.' | '/' | '(' | ')'))
        .collect();
    if let Some(rest) = phone.strip_prefix("00") {
        phone = format!("+{rest}");
    }
    if !phone.starts_with('+') {
        phone = format!("+39{phone}");
    }
    let digits = &phone[1..];
    let ok = (7..=15).contains(&digits.len())
        && digits.chars().all(|c| c.is_ascii_digit())
        && !digits.starts_with('0');
    ok.then_some(phone)
}

pub(crate) fn valid_email(email: &str) -> bool {
    match email.split_once('@') {
        Some((user, domain)) => {
            !user.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && !email.chars().any(char::is_whitespace)
                && !domain.contains('@')
        }
        None => false,
    }
}

fn country(value: Option<String>) -> Result<Option<String>, AppError> {
    match clean(value).map(|c| c.to_uppercase()) {
        Some(c) if c.len() == 2 && c.chars().all(|ch| ch.is_ascii_uppercase()) => Ok(Some(c)),
        Some(_) => Err(AppError::CountryInvalid),
        None => Ok(None),
    }
}

/// Controlli e normalizzazione prima di salvare: è il confine con l'esterno.
pub(crate) fn validate(mut input: PersonInput, today: NaiveDate) -> Result<PersonInput, AppError> {
    input.first_name = input.first_name.trim().to_owned();
    input.last_name = input.last_name.trim().to_owned();
    if input.first_name.is_empty() || input.last_name.is_empty() {
        return Err(AppError::PersonNameRequired);
    }
    input.tax_code = clean(input.tax_code).map(|c| tax_code::normalize(&c));
    if let Some(code) = &input.tax_code {
        let decoded = tax_code::decode(code, today).ok_or(AppError::TaxCodeInvalid)?;
        let sex = if decoded.sex == "F" { Sex::F } else { Sex::M };
        if input.birth_date.is_some_and(|d| d != decoded.birth_date)
            || input.sex.is_some_and(|s| s != sex)
        {
            return Err(AppError::TaxCodeMismatch);
        }
        input.birth_date = Some(decoded.birth_date);
        input.sex = Some(sex);
    }
    input.email = clean(input.email);
    if input.email.as_deref().is_some_and(|e| !valid_email(e)) {
        return Err(AppError::EmailInvalid);
    }
    input.phone = match clean(input.phone) {
        Some(p) => Some(normalize_phone(&p).ok_or(AppError::PhoneInvalid)?),
        None => None,
    };
    input.birth_country = country(input.birth_country)?;
    input.citizenship = country(input.citizenship)?;
    input.country = Some(country(input.country)?.unwrap_or_else(|| "IT".into()));
    input.province = clean(input.province).map(|p| p.to_uppercase());
    input.birth_place = clean(input.birth_place);
    input.street = clean(input.street);
    input.postal_code = clean(input.postal_code);
    input.city = clean(input.city);
    input.preferred_locale = clean(input.preferred_locale);
    Ok(input)
}

fn taken(e: sqlx::Error) -> AppError {
    match &e {
        sqlx::Error::Database(db) if db.constraint() == Some("person_tax_code") => {
            AppError::TaxCodeTaken
        }
        _ => e.into(),
    }
}

async fn fetch(conn: &mut sqlx::PgConnection, id: Uuid) -> Result<Person, AppError> {
    sqlx::query_as::<_, Person>(&format!(
        "select {PERSON_COLUMNS} from person p
         left join account a on a.tenant_id = p.tenant_id and a.person_id = p.id
         where p.id = $1"
    ))
    .bind(id)
    .fetch_optional(conn)
    .await?
    .ok_or(AppError::NotFound)
}

/// Scheda di una persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{id}", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Person),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn get(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Json<Person>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let person = fetch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(person))
}

const INPUT_COLUMNS: &str = "first_name, last_name, birth_date, sex, tax_code, birth_place,
    birth_country, citizenship, email, phone, street, postal_code, city, province, country,
    preferred_locale";

const VALUES: &str = "$1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16";

fn bind_input<'q>(
    query: sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments>,
    p: PersonInput,
) -> sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments> {
    query
        .bind(p.first_name)
        .bind(p.last_name)
        .bind(p.birth_date)
        .bind(p.sex)
        .bind(p.tax_code)
        .bind(p.birth_place)
        .bind(p.birth_country)
        .bind(p.citizenship)
        .bind(p.email)
        .bind(p.phone)
        .bind(p.street)
        .bind(p.postal_code)
        .bind(p.city)
        .bind(p.province)
        .bind(p.country)
        .bind(p.preferred_locale)
}

/// Inserisce una persona già validata (`validate`).
pub(crate) async fn insert(
    conn: &mut sqlx::PgConnection,
    input: PersonInput,
) -> Result<Uuid, AppError> {
    Ok(bind_input(
        sqlx::query(&format!(
            "insert into person ({INPUT_COLUMNS}) values ({VALUES}) returning id"
        )),
        input,
    )
    .fetch_one(conn)
    .await
    .map_err(taken)?
    .get("id"))
}

/// Sostituisce i dati di una persona con quelli già validati (fusione).
pub(crate) async fn overwrite(
    conn: &mut sqlx::PgConnection,
    id: Uuid,
    input: PersonInput,
) -> Result<(), AppError> {
    bind_input(
        sqlx::query(&format!(
            "update person set ({INPUT_COLUMNS}) = row({VALUES}), tax_code_status = 'valid' where id = $17"
        )),
        input,
    )
    .bind(id)
    .execute(conn)
    .await
    .map_err(taken)?;
    Ok(())
}

/// Nuova persona. Permesso `person.write`.
#[utoipa::path(post, path = "/persons", tag = "persons", request_body = PersonInput,
    security(("session" = [])),
    responses((status = 201, body = Person),
              (status = 400, body = ErrorBody, description = "`person.name_required`, `person.tax_code_invalid`, `person.tax_code_mismatch`, `person.email_invalid`, `person.phone_invalid`, `person.country_invalid`"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 409, body = ErrorBody, description = "`person.tax_code_taken`")))]
pub async fn create(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(input): Json<PersonInput>,
) -> Result<(StatusCode, Json<Person>), AppError> {
    let input = validate(input, crate::tenancy::today_offline())?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let id = insert(&mut tx, input).await?;
    events::emit(&mut tx, "person.created", "person", id, json!({})).await?;
    let person = fetch(&mut tx, id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(person)))
}

/// Modifica della scheda: si mandano tutti i campi. Permesso `person.write`.
#[utoipa::path(put, path = "/persons/{id}", tag = "persons", params(("id" = Uuid, Path)),
    request_body = PersonInput, security(("session" = [])),
    responses((status = 200, body = Person),
              (status = 400, body = ErrorBody, description = "Come nella creazione"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`person.tax_code_taken`")))]
pub async fn update(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(input): Json<PersonInput>,
) -> Result<Json<Person>, AppError> {
    let input = validate(input, crate::tenancy::today_offline())?;
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_WRITE).await?;
    let updated = bind_input(
        sqlx::query(&format!(
            "update person set ({INPUT_COLUMNS}) = row({VALUES}), tax_code_status = 'valid'
             where id = $17 and deleted_at is null and merged_into_person_id is null"
        )),
        input,
    )
    .bind(id)
    .execute(&mut *tx)
    .await
    .map_err(taken)?
    .rows_affected();
    if updated == 0 {
        return Err(AppError::NotFound);
    }
    events::emit(&mut tx, "person.updated", "person", id, json!({})).await?;
    let person = fetch(&mut tx, id).await?;
    tx.commit().await?;
    Ok(Json(person))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telefoni() {
        assert_eq!(
            normalize_phone("333 123 4567").as_deref(),
            Some("+393331234567")
        );
        assert_eq!(
            normalize_phone("0039 045 1234567").as_deref(),
            Some("+390451234567")
        );
        assert_eq!(
            normalize_phone("+41 79 123 45 67").as_deref(),
            Some("+41791234567")
        );
        assert_eq!(normalize_phone("12"), None);
        assert_eq!(normalize_phone("+39 abc"), None);
    }

    #[test]
    fn email() {
        assert!(valid_email("anna@esempio.it"));
        assert!(!valid_email("anna@esempio"));
        assert!(!valid_email("anna esempio.it"));
        assert!(!valid_email("a b@esempio.it"));
    }
}

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct SearchQuery {
    /// Nome, codice fiscale, email o telefono; tollera piccoli errori di battitura nel nome.
    pub q: String,
}

/// Ricerca globale (barra in alto): le 8 persone più vicine. Senza `person.read` non trova nessuno.
#[utoipa::path(get, path = "/search", tag = "persons", params(SearchQuery), security(("session" = [])),
    responses((status = 200, body = Vec<PersonRow>)))]
pub async fn search(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(query): Query<SearchQuery>,
) -> Result<Json<Vec<PersonRow>>, AppError> {
    let q = query.q.trim();
    if q.chars().count() < 2 {
        return Ok(Json(vec![]));
    }
    let mut tx = current.begin(&state.pool).await?;
    if !crate::permissions::has(&mut tx, current.id, PERSON_READ).await?
        || !current.tenant.backoffice
    {
        return Ok(Json(vec![]));
    }
    let like = format!("%{}%", like_escape(q));
    let digits: String = q.chars().filter(char::is_ascii_digit).collect();
    let items = sqlx::query_as::<_, PersonRow>(
        "select id, first_name, last_name, birth_date, tax_code, email, phone, city
         from person
         where deleted_at is null and archived_at is null and merged_into_person_id is null
           and ((first_name || ' ' || last_name) % $1 or (last_name || ' ' || first_name) ilike $2
                or (first_name || ' ' || last_name) ilike $2 or tax_code ilike $2 or email ilike $2
                or (length($3) >= 5 and phone like '%' || $3 || '%'))
         order by greatest(similarity(first_name || ' ' || last_name, $1),
                           similarity(last_name || ' ' || first_name, $1)) desc,
                  lower(last_name), lower(first_name)
         limit 8",
    )
    .bind(q)
    .bind(&like)
    .bind(&digits)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(items))
}

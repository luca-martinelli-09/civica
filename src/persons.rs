//! Persone dell'ente: elenco con ricerca, ordinamento e pagine; scheda, creazione e modifica con
//! il controllo del codice fiscale.

use std::collections::HashMap;

use axum::Json;
use axum::extract::Query;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use laravel::db::sqlx::AssertSqlSafe;
use laravel::db::{self, col};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable, Params, Valid};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{self, PersonPolicy};
use crate::pagination::{Page, PageQuery};
use crate::support::time::{from_naive, to_naive, to_utc};
use crate::tax_code;

pub use crate::models::Sex;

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
    current: CurrentAccount,
    Query(query): Query<PersonQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Page<PersonRow>>> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    let mut people = models::Person::query().filter(models::Person::is_current());
    for word in query.q.as_deref().unwrap_or_default().split_whitespace() {
        people = people.filter(
            models::Person::first_name.contains(word)
                | models::Person::last_name.contains(word)
                | models::Person::tax_code.contains(word)
                | models::Person::email.contains(word)
                | models::Person::phone.contains(word),
        );
    }
    let total = people.count().await?;
    for (expr, desc) in ordering(query.sort.as_deref()) {
        let expr = db::raw!(AssertSqlSafe(*expr));
        people = people.order_by(if *desc { expr.desc() } else { expr.asc() });
    }
    let people = people
        .limit(page.per_page().into())
        .offset(u64::try_from(page.offset()).unwrap_or_default())
        .get()
        .await?;
    let lights = document_lights(&people).await?;
    let items = people
        .into_iter()
        .map(|p| PersonRow {
            document_light: lights.get(&p.id).cloned(),
            ..PersonRow::from(p)
        })
        .collect();
    Ok(Json(
        page.wrap(items, i64::try_from(total).unwrap_or(i64::MAX)),
    ))
}

/// Come `order_by`, per il query builder: `nulls last` diventa un ordinamento su `is null`.
fn ordering(sort: Option<&str>) -> &'static [(&'static str, bool)] {
    match sort.unwrap_or("last_name") {
        "first_name" => &[("lower(first_name)", false), ("lower(last_name)", false)],
        "-first_name" => &[("lower(first_name)", true), ("lower(last_name)", true)],
        "birth_date" => &[
            ("birth_date is null", false),
            ("birth_date", false),
            ("lower(last_name)", false),
        ],
        "-birth_date" => &[
            ("birth_date is null", false),
            ("birth_date", true),
            ("lower(last_name)", false),
        ],
        "city" => &[
            ("city is null", false),
            ("lower(city)", false),
            ("lower(last_name)", false),
        ],
        "-city" => &[
            ("city is null", false),
            ("lower(city)", true),
            ("lower(last_name)", false),
        ],
        "-last_name" => &[("lower(last_name)", true), ("lower(first_name)", true)],
        _ => &[("lower(last_name)", false), ("lower(first_name)", false)],
    }
}

/// Il semaforo dei documenti di ogni persona della pagina.
async fn document_lights(people: &[models::Person]) -> laravel::Result<HashMap<Uuid, String>> {
    let ids: Vec<Uuid> = people.iter().map(|p| p.id).collect();
    let sql = format!(
        "select p.id, {} as light from person p where p.id = any($1)",
        crate::documents::light_of("p.id")
    );
    let rows = db::default_connection_for::<db::sqlx::Postgres>()?
        .query(AssertSqlSafe(sql))
        .bind(ids)
        .select()
        .await?;
    let mut lights = HashMap::new();
    for row in rows {
        use db::sqlx::Row as _;
        if let Some(light) = row.try_get::<Option<String>, _>("light")? {
            lights.insert(row.try_get("id")?, light);
        }
    }
    Ok(lights)
}

impl From<models::Person> for PersonRow {
    fn from(p: models::Person) -> Self {
        Self {
            document_light: None,
            id: p.id,
            first_name: p.first_name,
            last_name: p.last_name,
            birth_date: p.birth_date.map(to_naive),
            tax_code: p.tax_code,
            email: p.email,
            phone: p.phone,
            city: p.city,
        }
    }
}

// Chi può scriverla lo decide `PersonPolicy`; il resto dei controlli è in `validate`.
/// Dati della scheda, uguali in creazione e modifica. Testi vuoti = campo vuoto.
#[laravel::input]
#[validate(anyone)]
#[derive(Clone, Default, utoipa::ToSchema)]
pub struct PersonInput {
    #[validate(required.message("person.name_required"))]
    pub first_name: String,
    #[validate(required.message("person.name_required"))]
    pub last_name: String,
    #[schema(value_type = Option<NaiveDate>)]
    pub birth_date: Option<laravel::time::civil::Date>,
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
        if input
            .birth_date
            .is_some_and(|d| to_naive(d) != decoded.birth_date)
            || input.sex.is_some_and(|s| s != sex)
        {
            return Err(AppError::TaxCodeMismatch);
        }
        input.birth_date = Some(from_naive(decoded.birth_date));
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

/// Il codice fiscale c'è già in un'altra scheda.
fn tax_code_taken(e: laravel::Error) -> laravel::Error {
    let constraint = e
        .downcast_ref::<db::sqlx::Error>()
        .and_then(|e| e.as_database_error())
        .and_then(|e| e.constraint().map(str::to_owned));
    match constraint.as_deref() {
        Some("person_tax_code") => AppError::TaxCodeTaken.into(),
        _ => e,
    }
}

/// La scheda: i dati della persona, lo stato del suo account e se la sua email è bloccata.
async fn card(p: models::Person) -> laravel::Result<Person> {
    let account_status: Option<String> = db::table("account")
        .filter(col("person_id").eq(p.id))
        .value("status")
        .await?;
    let email_suppressed = match p.email.as_deref() {
        Some(email) => {
            db::table("platform.email_suppression")
                .filter(col("email").eq(email.to_lowercase()) & col("suppressed").eq(true))
                .exists()
                .await?
        }
        None => false,
    };
    Ok(Person {
        id: p.id,
        first_name: p.first_name,
        last_name: p.last_name,
        birth_date: p.birth_date.map(to_naive),
        sex: p.sex,
        tax_code: p.tax_code,
        birth_place: p.birth_place,
        birth_country: p.birth_country,
        citizenship: p.citizenship,
        email: p.email,
        phone: p.phone,
        street: p.street,
        postal_code: p.postal_code,
        city: p.city,
        province: p.province,
        country: p.country,
        preferred_locale: p.preferred_locale,
        created_at: to_utc(p.created_at),
        account_status,
        deleted_at: p.deleted_at.map(to_utc),
        tax_code_status: p.tax_code_status,
        merged_into_person_id: p.merged_into_person_id,
        deceased_on: p.deceased_on.map(to_naive),
        email_suppressed,
    })
}

/// Scheda di una persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{id}", tag = "persons", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Person),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn get(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<Person>> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    let person = models::Person::find_or_fail(id).await?;
    Ok(Json(card(person).await?))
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
        .bind(p.birth_date.map(to_naive))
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
    current: CurrentAccount,
    Valid(input): Valid<PersonInput>,
) -> laravel::Result<(StatusCode, Json<Person>)> {
    let p = validate(input.clone(), crate::tenancy::today_offline())?;
    current.authorize(PersonPolicy::create, ()).await?;
    let person = create!(models::Person {
        first_name: p.first_name,
        last_name: p.last_name,
        birth_date: p.birth_date,
        sex: p.sex,
        tax_code: p.tax_code,
        birth_place: p.birth_place,
        birth_country: p.birth_country,
        citizenship: p.citizenship,
        email: p.email,
        phone: p.phone,
        street: p.street,
        postal_code: p.postal_code,
        city: p.city,
        province: p.province,
        country: p.country.unwrap_or_else(|| "IT".into()),
        preferred_locale: p.preferred_locale,
    })
    .await
    .map_err(tax_code_taken)?;
    events::record("person.created", "person", person.id, json!({})).await?;
    Ok((StatusCode::CREATED, Json(card(person).await?)))
}

/// Modifica della scheda: si mandano tutti i campi. Permesso `person.write`.
#[utoipa::path(put, path = "/persons/{id}", tag = "persons", params(("id" = Uuid, Path)),
    request_body = PersonInput, security(("session" = [])),
    responses((status = 200, body = Person),
              (status = 400, body = ErrorBody, description = "Come nella creazione"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`person.tax_code_taken`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(input): Valid<PersonInput>,
) -> laravel::Result<Json<Person>> {
    let p = validate(input.clone(), crate::tenancy::today_offline())?;
    let mut person = models::Person::find_or_fail(id).await?;
    current.authorize(PersonPolicy::update, &person).await?;
    update!(person {
        first_name: p.first_name,
        last_name: p.last_name,
        birth_date: p.birth_date,
        sex: p.sex,
        tax_code: p.tax_code,
        birth_place: p.birth_place,
        birth_country: p.birth_country,
        citizenship: p.citizenship,
        email: p.email,
        phone: p.phone,
        street: p.street,
        postal_code: p.postal_code,
        city: p.city,
        province: p.province,
        country: p.country.unwrap_or_else(|| "IT".into()),
        preferred_locale: p.preferred_locale,
        tax_code_status: "valid",
    })
    .await
    .map_err(tax_code_taken)?;
    events::record("person.updated", "person", person.id, json!({})).await?;
    Ok(Json(card(person).await?))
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
    current: CurrentAccount,
    Query(query): Query<SearchQuery>,
) -> laravel::Result<Json<Vec<PersonRow>>> {
    let q = query.q.trim();
    if q.chars().count() < 2 || !current.can(PersonPolicy::view_any, ()).await? {
        return Ok(Json(vec![]));
    }
    let like = format!("%{}%", like_escape(q));
    let digits: String = q.chars().filter(char::is_ascii_digit).collect();
    let people = models::Person::query()
        .filter(models::Person::is_current())
        .filter(
            db::raw!(
                "(first_name || ' ' || last_name) % {q} or (last_name || ' ' || first_name) ilike {like}
                 or (first_name || ' ' || last_name) ilike {like}"
            ) | models::Person::tax_code.contains(q)
                | models::Person::email.contains(q)
                | db::raw!("length({digits}) >= 5 and phone like '%' || {digits} || '%'"),
        )
        .order_by(
            db::raw!(
                "greatest(similarity(first_name || ' ' || last_name, {q}),
                          similarity(last_name || ' ' || first_name, {q}))"
            )
            .desc(),
        )
        .order_by(db::raw!("lower(last_name)").asc())
        .order_by(db::raw!("lower(first_name)").asc())
        .limit(8)
        .get()
        .await?;
    Ok(Json(people.into_iter().map(PersonRow::from).collect()))
}

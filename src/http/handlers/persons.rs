//! Persone dell'ente: elenco con ricerca, ordinamento e pagine; scheda, creazione e modifica con
//! il controllo del codice fiscale.

use crate::http::Query;
use crate::http::Valid;
use chrono::{DateTime, NaiveDate, Utc};
use laravel::db;
use laravel::db::sqlx::AssertSqlSafe;
use laravel::http::{Created, Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable, Inject};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::AppState;
use crate::actions::custom_fields::save_person;
use crate::actions::data::persons as data;
use crate::actions::media::{self, Collection};
use crate::actions::party_filters::{PartyFilters, conditions};
use crate::actions::persons::{PersonInput, store as insert, tax_code_taken, validate};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::events;
use crate::models::{self, Person as PersonModel, PersonPolicy};
use crate::pagination::{Page, PageQuery};
use crate::permissions::PERSON_WRITE;
use crate::support::time::{to_naive, to_utc};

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
    /// Indirizzo della foto; cambia a ogni nuova foto.
    pub photo_url: Option<String>,
    #[sqlx(skip)]
    pub tags: Vec<String>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PersonQuery {
    /// Cerca in nome, cognome, codice fiscale, email e telefono (anche "cognome nome").
    pub q: Option<String>,
    /// `last_name` (predefinito), `first_name`, `birth_date`, `city`; prefisso `-` per l'ordine inverso.
    pub sort: Option<String>,
    /// Solo le persone archiviate, al posto di quelle dell'anagrafica.
    #[serde(default)]
    pub archived: bool,
}

/// Elenco delle persone. Permesso `person.read`.
#[utoipa::path(get, path = "/persons", tag = "persons", params(PersonQuery, PartyFilters, PageQuery), security(("session" = [])),
    responses((status = 200, body = Page<PersonRow>),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro o un ordine che non si legge"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(
    current: CurrentAccount,
    Query(query): Query<PersonQuery>,
    Query(filters): Query<PartyFilters>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Page<PersonRow>>> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    let order = ordering(query.sort.as_deref()).ok_or_else(|| {
        laravel::abort_with(laravel::http::StatusCode::BAD_REQUEST, "request.invalid")
    })?;
    let mut people = models::Person::query().filter(if query.archived {
        models::Person::archived_at.is_not_null()
            & models::Person::deleted_at.is_null()
            & models::Person::merged_into_person_id.is_null()
    } else {
        models::Person::is_current()
    });
    for c in conditions(&current, &filters).await? {
        people = people.filter(c);
    }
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
    for (expr, desc) in order {
        let expr = db::raw!(AssertSqlSafe(*expr));
        people = people.order_by(if *desc { expr.desc() } else { expr.asc() });
    }
    people = people.order_by(models::Person::id.asc());
    let people = people
        .limit(page.per_page().into())
        .offset(u64::try_from(page.offset()).unwrap_or_default())
        .get()
        .await?;
    let lights = data::document_lights(&people).await?;
    let ids: Vec<Uuid> = people.iter().map(|p| p.id).collect();
    let photos = media::latest_ids(Collection::PartyPhoto, &ids).await?;
    let items = people
        .into_iter()
        .map(|p| PersonRow {
            document_light: lights.get(&p.id).cloned(),
            photo_url: media::versioned(
                &format!("/api/persons/{}/photo", p.id),
                photos.get(&p.id).copied(),
            ),
            ..PersonRow::from(p)
        })
        .collect();
    Ok(Json(
        page.wrap(items, i64::try_from(total).unwrap_or(i64::MAX)),
    ))
}

/// Come `order_by`, per il query builder: `nulls last` diventa un ordinamento su `is null`. Un
/// ordine fuori elenco è `None`; l'ultimo criterio è sempre l'`id`, per pagine stabili.
fn ordering(sort: Option<&str>) -> Option<&'static [(&'static str, bool)]> {
    Some(match sort.unwrap_or("last_name") {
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
        "last_name" => &[("lower(last_name)", false), ("lower(first_name)", false)],
        _ => return None,
    })
}

/// Le righe con l'indirizzo della foto, preso con una sola query.
pub async fn with_photos(rows: Vec<PersonRow>) -> laravel::Result<Vec<PersonRow>> {
    let ids: Vec<Uuid> = rows.iter().map(|r| r.id).collect();
    let photos = media::latest_ids(Collection::PartyPhoto, &ids).await?;
    Ok(rows
        .into_iter()
        .map(|r| PersonRow {
            photo_url: media::versioned(
                &format!("/api/persons/{}/photo", r.id),
                photos.get(&r.id).copied(),
            ),
            ..r
        })
        .collect())
}

/// I tag di una scheda, dall'array jsonb.
pub fn tags_of(v: &serde_json::Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| t.as_str().map(str::to_owned))
        .collect()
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
            photo_url: None,
            tags: tags_of(&p.tags),
        }
    }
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
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    /// Stato dell'account di accesso, se la persona ne ha uno (`invited`, `active`, `disabled`).
    pub account_status: Option<String>,
    /// Nel cestino da questo momento: ripristinabile per 30 giorni.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub deleted_at: Option<DateTime<Utc>>,
    /// `valid` o `to_verify` (codice importato che non supera il controllo, da sistemare).
    pub tax_code_status: String,
    /// Scheda doppia unita in quest'altra.
    pub merged_into_person_id: Option<Uuid>,
    pub deceased_on: Option<NaiveDate>,
    /// L'email rimbalza o è stata segnalata come spam: non riceve nulla finché non cambia.
    pub email_suppressed: bool,
    /// Indirizzo della foto; cambia a ogni nuova foto.
    pub photo_url: Option<String>,
    /// Archiviata da questo momento: fuori dall'elenco dell'anagrafica, si ripristina.
    #[sqlx(skip)]
    pub archived_at: Option<DateTime<Utc>>,
    #[sqlx(skip)]
    pub tags: Vec<String>,
}

/// La scheda: i dati della persona, lo stato del suo account e se la sua email è bloccata.
async fn card(p: models::Person) -> laravel::Result<Person> {
    let account_status = data::account_status(p.id).await?;
    let email_suppressed = match p.email.as_deref() {
        Some(email) => data::email_suppressed(email).await?,
        None => false,
    };
    let photo = media::first(Collection::PartyPhoto, p.id).await?;
    Ok(Person {
        photo_url: media::url(&format!("/api/persons/{}/photo", p.id), photo.as_ref()),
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
        archived_at: p.archived_at.map(to_utc),
        tags: tags_of(&p.tags),
        tax_code_status: p.tax_code_status,
        merged_into_person_id: p.merged_into_person_id,
        deceased_on: p.deceased_on.map(to_naive),
        email_suppressed,
    })
}

/// Scheda di una persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Person),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(current: CurrentAccount, person: PersonModel) -> laravel::Result<Json<Person>> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    Ok(Json(card(person).await?))
}

/// Nuova persona. Permesso `person.write`.
#[utoipa::path(post, path = "/persons", tag = "persons", request_body = PersonInput,
    security(("session" = [])),
    responses((status = 201, body = Person),
              (status = 400, body = ErrorBody, description = "`person.name_required`, `person.tax_code_invalid`, `person.tax_code_mismatch`, `person.email_invalid`, `person.phone_invalid`, `person.country_invalid`"),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 409, body = ErrorBody, description = "`person.tax_code_taken`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(input): Valid<PersonInput>,
) -> laravel::Result<Created<Person>> {
    let p = validate(input.clone(), crate::tenancy::today_offline())?;
    current.authorize(PersonPolicy::create, ()).await?;
    let person = insert(p).await.map_err(tax_code_taken)?;
    if let Some(custom) = input.custom {
        save_person(&state, &current, person.id, custom).await?;
    }
    events::emit("person.created", "person", person.id, json!({})).await?;
    Ok(Created(card(person).await?))
}

/// Modifica della scheda: si mandano tutti i campi. Permesso `person.write`.
#[utoipa::path(put, path = "/persons/{person}", tag = "persons", params(("person" = Uuid, Path)),
    request_body = PersonInput, security(("session" = [])),
    responses((status = 200, body = Person),
              (status = 400, body = ErrorBody, description = "Come nella creazione"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`person.tax_code_taken`")))]
pub async fn update(
    state: Inject<AppState>,
    current: CurrentAccount,
    mut person: PersonModel,
    Valid(input): Valid<PersonInput>,
) -> laravel::Result<Json<Person>> {
    let p = validate(input.clone(), crate::tenancy::today_offline())?;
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
    if let Some(custom) = input.custom {
        save_person(&state, &current, person.id, custom).await?;
    }
    events::emit("person.updated", "person", person.id, json!({})).await?;
    Ok(Json(card(person).await?))
}

/// Sposta una persona nel cestino. Chi ha un account attivo si disattiva prima. Permesso `person.write`.
#[utoipa::path(delete, path = "/persons/{person}", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Nel cestino"),
              (status = 400, body = ErrorBody, description = "`person.has_account`: ha un account attivo"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(
    current: CurrentAccount,
    mut person: PersonModel,
) -> laravel::Result<NoContent> {
    current.require(PERSON_WRITE).await?;
    if person.deleted_at.is_some() {
        return Err(AppError::NotFound.into());
    }
    let id = person.id;
    let has_account = models::Account::query()
        .filter(models::Account::person_id.eq(id) & models::Account::status.eq("active"))
        .exists()
        .await?;
    if has_account {
        return Err(AppError::PersonHasAccount.into());
    }
    update!(person {
        deleted_at: laravel::now().timestamp(),
        deleted_by_account_id: current.id,
    })
    .await?;
    events::emit("person.deleted", "person", id, json!({})).await?;
    Ok(NoContent)
}

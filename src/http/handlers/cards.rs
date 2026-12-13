//! Tessere di affiliazione: per persona, ente di affiliazione, unità e stagione, con numero, tipo,
//! validità e assicurazione. L'esportazione dà il file da caricare sul portale dell'ente di affiliazione.

use crate::http::Query;
use crate::http::Valid;
use axum::response::Response;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Inject};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::actions::affiliations::cards_table;
use crate::actions::data::cards as data;
use crate::actions::data::cards::CardSort;
pub use crate::actions::data::cards::{CARD_SELECT, Card};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, CardPolicy};
use crate::pagination::{Page, PageQuery};
use crate::support::time::to_naive;
use crate::tabular::FileFormat;

/// Dove sta la tessera rispetto a oggi.
#[derive(
    Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::prelude::Enum, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CardValidity {
    Valid,
    Expired,
    Future,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct CardsQuery {
    #[param(nullable)]
    pub affiliation_body_id: Option<Uuid>,
    #[param(nullable)]
    pub season_id: Option<Uuid>,
    /// Solo quelle valide in questo giorno.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub valid_on: Option<laravel::time::civil::Date>,
    /// Cerca in nome, cognome e numero (ogni parola).
    pub q: Option<String>,
    /// Il tipo di tessera.
    pub card_type: Option<String>,
    /// Valide oggi, scadute o future (giorno italiano).
    #[param(nullable, inline)]
    pub validity: Option<CardValidity>,
    /// Scadenza dal giorno, compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub valid_to_from: Option<laravel::time::civil::Date>,
    /// Scadenza fino al giorno, compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub valid_to_to: Option<laravel::time::civil::Date>,
    /// Solo senza numero (`true`) o solo con (`false`).
    pub without_number: Option<bool>,
    /// Ordine; predefinito `name` (per ente e cognome).
    #[param(nullable, inline)]
    pub sort: Option<CardSort>,
}

/// Tessere di affiliazione a pagine, con filtri e ordine. Permesso `person.read`.
#[utoipa::path(get, path = "/cards", tag = "persons", params(CardsQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = Page<Card>),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<CardsQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Page<Card>>> {
    current.authorize(CardPolicy::view_any, ()).await?;
    let validity = q.validity.map(|v| match v {
        CardValidity::Valid => "valid",
        CardValidity::Expired => "expired",
        CardValidity::Future => "future",
    });
    let card_type = q
        .card_type
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty());
    let filters = data::CardFilters {
        affiliation_body_id: q.affiliation_body_id,
        season_id: q.season_id,
        valid_on: q.valid_on.map(to_naive),
        q: q.q.as_deref(),
        card_type,
        validity,
        valid_to_from: q.valid_to_from.map(to_naive),
        valid_to_to: q.valid_to_to.map(to_naive),
        without_number: q.without_number,
        sort: q.sort.unwrap_or(CardSort::Name),
    };
    let (rows, total) = data::list(&filters, &page).await?;
    Ok(Json(page.wrap(rows, total)))
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct TypesQuery {
    pub affiliation_body_id: Uuid,
}

/// I tipi di tessera usati con un ente di affiliazione (le scelte del filtro). Permesso `person.read`.
#[utoipa::path(get, path = "/cards/types", tag = "persons", params(TypesQuery), security(("session" = [])),
    responses((status = 200, body = Vec<String>)))]
pub async fn types(
    current: CurrentAccount,
    Query(q): Query<TypesQuery>,
) -> laravel::Result<Json<Vec<String>>> {
    current.authorize(CardPolicy::view_any, ()).await?;
    let rows = data::types(q.affiliation_body_id).await?;
    Ok(Json(rows.into_iter().map(|(t,)| t).collect()))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CardsInput {
    /// Una o più persone: la stessa tessera per tutte (tesseramento di inizio stagione).
    pub person_ids: Vec<Uuid>,
    pub affiliation_body_id: Uuid,
    pub section_id: Option<Uuid>,
    pub season_id: Option<Uuid>,
    /// Numero: solo con una persona sola.
    pub card_number: Option<String>,
    pub card_type: Option<String>,
    #[schema(value_type = NaiveDate)]
    pub valid_from: laravel::time::civil::Date,
    #[schema(value_type = NaiveDate)]
    pub valid_to: laravel::time::civil::Date,
    pub insurance: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct CardsCreated {
    pub created: usize,
    /// Persone che avevano già una tessera dello stesso ente con validità sovrapposta: saltate.
    pub skipped: Vec<Uuid>,
}

/// Registra tessere di affiliazione, anche in blocco; chi ne ha già una sovrapposta dello stesso
/// ente viene saltato. Permesso `person.write`.
#[utoipa::path(post, path = "/cards", tag = "persons", request_body = CardsInput, security(("session" = [])),
    responses((status = 201, body = CardsCreated),
              (status = 400, body = ErrorBody, description = "`structure.dates_invalid`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(c): Valid<CardsInput>,
) -> laravel::Result<Created<CardsCreated>> {
    let number = c
        .card_number
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    if c.valid_to < c.valid_from || (number.is_some() && c.person_ids.len() != 1) {
        return Err(AppError::DatesInvalid.into());
    }
    current.authorize(CardPolicy::write, ()).await?;
    let (valid_from, valid_to) = (c.valid_from, c.valid_to);
    let mut out = CardsCreated {
        created: 0,
        skipped: vec![],
    };
    for person in &c.person_ids {
        let overlap = models::Card::query()
            .filter(models::Card::person_id.eq(person))
            .filter(models::Card::affiliation_body_id.eq(c.affiliation_body_id))
            .filter(models::Card::valid_from.le(valid_to) & models::Card::valid_to.ge(valid_from))
            .exists()
            .await?;
        if overlap {
            out.skipped.push(*person);
            continue;
        }
        create!(models::Card {
            person_id: person,
            affiliation_body_id: c.affiliation_body_id,
            section_id: c.section_id,
            season_id: c.season_id,
            card_number: number,
            card_type: c.card_type.as_deref().filter(|t| !t.is_empty()),
            valid_from,
            valid_to,
            insurance: c.insurance.as_deref().filter(|i| !i.is_empty()),
        })
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) if db.is_foreign_key_violation() => AppError::NotFound,
            _ => e.into(),
        })?;
        out.created += 1;
    }
    Ok(Created(out))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CardNumber {
    pub card_number: Option<String>,
}

/// Assegna o corregge il numero di una tessera (di solito arriva dal portale dopo il caricamento).
/// Permesso `person.write`.
#[utoipa::path(put, path = "/cards/{card}/number", tag = "persons", params(("card" = Uuid, Path)),
    request_body = CardNumber, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn set_number(
    current: CurrentAccount,
    mut card: models::Card,
    Valid(n): Valid<CardNumber>,
) -> laravel::Result<NoContent> {
    current.authorize(CardPolicy::write, ()).await?;
    let card_number = n
        .card_number
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    update!(card { card_number }).await?;
    Ok(NoContent)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CardChange {
    pub card_number: Option<String>,
    pub card_type: Option<String>,
    #[schema(value_type = NaiveDate)]
    pub valid_from: laravel::time::civil::Date,
    #[schema(value_type = NaiveDate)]
    pub valid_to: laravel::time::civil::Date,
    pub insurance: Option<String>,
}

/// Corregge una tessera: numero, tipo, validità e assicurazione; la validità non può sovrapporsi
/// a un'altra tessera dello stesso ente. Permesso `person.write`.
#[utoipa::path(put, path = "/cards/{card}", tag = "persons", params(("card" = Uuid, Path)),
    request_body = CardChange, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`structure.dates_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    mut card: models::Card,
    Valid(c): Valid<CardChange>,
) -> laravel::Result<NoContent> {
    current.authorize(CardPolicy::write, ()).await?;
    let (valid_from, valid_to) = (c.valid_from, c.valid_to);
    let overlap = models::Card::query()
        .filter(models::Card::id.ne(card.id))
        .filter(models::Card::person_id.eq(card.person_id))
        .filter(models::Card::affiliation_body_id.eq(card.affiliation_body_id))
        .filter(models::Card::valid_from.le(valid_to) & models::Card::valid_to.ge(valid_from))
        .exists()
        .await?;
    if valid_to < valid_from || overlap {
        return Err(AppError::DatesInvalid.into());
    }
    let text = |v: &Option<String>| {
        v.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    update!(card {
        card_number: text(&c.card_number),
        card_type: text(&c.card_type),
        valid_from,
        valid_to,
        insurance: text(&c.insurance),
    })
    .await?;
    Ok(NoContent)
}

/// Elimina una tessera registrata per errore. Permesso `person.write`.
#[utoipa::path(delete, path = "/cards/{card}", tag = "persons", params(("card" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminata"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn destroy(current: CurrentAccount, card: models::Card) -> laravel::Result<NoContent> {
    current.authorize(CardPolicy::write, ()).await?;
    models::Card::query()
        .filter(models::Card::id.eq(card.id))
        .delete()
        .await?;
    Ok(NoContent)
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ExportQuery {
    pub affiliation_body_id: Uuid,
    #[param(nullable)]
    pub season_id: Option<Uuid>,
    /// `csv` (predefinito), `xlsx` o `pdf`.
    #[param(inline)]
    #[param(nullable)]
    pub format: Option<FileFormat>,
}

/// File per il portale dell'ente di affiliazione: anagrafica completa e dati della tessera, una
/// riga per tessera. Permesso `person.read`.
#[utoipa::path(get, path = "/cards/export", tag = "persons", params(ExportQuery), security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream")))]
pub async fn export(
    state: Inject<AppState>,
    current: CurrentAccount,
    Query(q): Query<ExportQuery>,
) -> Result<Response, AppError> {
    current.authorize(CardPolicy::view_any, ()).await?;
    let table = cards_table(
        &current.tenant.default_locale,
        q.affiliation_body_id,
        q.season_id,
    )
    .await?;
    table
        .download(
            q.format.unwrap_or(FileFormat::Csv),
            state.pdf_service.as_deref(),
            "Tessere",
        )
        .await
}

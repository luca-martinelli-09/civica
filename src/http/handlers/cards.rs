//! Tessere di affiliazione: per persona, ente di affiliazione, unità e stagione, con numero, tipo,
//! validità e assicurazione. L'esportazione dà il file da caricare sul portale dell'ente di affiliazione.

use crate::http::Query;
use crate::http::Valid;
use crate::sql::Fetch as _;
use axum::response::Response;
use chrono::NaiveDate;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::{Authorizable as _, Inject};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::actions::affiliations::cards_table;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, CardPolicy};
use crate::pagination::{Page, PageQuery};
use crate::support::time::to_naive;
use crate::tabular::FileFormat;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Card {
    pub id: Uuid,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub affiliation_body_id: Uuid,
    pub body_name: String,
    pub section_id: Option<Uuid>,
    pub season_id: Option<Uuid>,
    pub card_number: Option<String>,
    pub card_type: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: NaiveDate,
    pub insurance: Option<String>,
}

pub(crate) const CARD_SELECT: &str = "select c.id, c.person_id, p.first_name, p.last_name, c.affiliation_body_id, b.name as body_name,
        c.section_id, c.season_id, c.card_number, c.card_type, c.valid_from, c.valid_to, c.insurance
     from card c
     join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
     join affiliation_body b on b.tenant_id = c.tenant_id and b.id = c.affiliation_body_id";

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

/// L'ordine dell'elenco; `-` davanti per l'inverso.
#[derive(
    Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::prelude::Enum, utoipa::ToSchema,
)]
pub enum CardSort {
    #[serde(rename = "name")]
    Name,
    #[serde(rename = "-name")]
    NameDesc,
    #[serde(rename = "number")]
    Number,
    #[serde(rename = "-number")]
    NumberDesc,
    #[serde(rename = "type")]
    Type,
    #[serde(rename = "-type")]
    TypeDesc,
    #[serde(rename = "valid_to")]
    ValidTo,
    #[serde(rename = "-valid_to")]
    ValidToDesc,
}

impl CardSort {
    /// Sulle colonne di `CARD_SELECT` (`x`), sempre chiuso da `x.id`, per pagine stabili.
    fn sql(self) -> &'static str {
        match self {
            Self::Name => {
                "x.body_name, lower(x.last_name), lower(x.first_name), x.valid_from desc, x.id"
            }
            Self::NameDesc => {
                "x.body_name, lower(x.last_name) desc, lower(x.first_name) desc, x.valid_from desc, x.id"
            }
            Self::Number => "x.card_number nulls last, lower(x.last_name), x.id",
            Self::NumberDesc => "x.card_number desc nulls last, lower(x.last_name), x.id",
            Self::Type => "x.card_type nulls last, lower(x.last_name), x.id",
            Self::TypeDesc => "x.card_type desc nulls last, lower(x.last_name), x.id",
            Self::ValidTo => "x.valid_to, lower(x.last_name), x.id",
            Self::ValidToDesc => "x.valid_to desc, lower(x.last_name), x.id",
        }
    }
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

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: Card,
    total: i64,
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
    let order = q.sort.unwrap_or(CardSort::Name).sql();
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
    // SQL: join con persona ed ente, filtri facoltativi, conteggio a finestra, ordine da un elenco fisso
    let (rows, total) = page
    .fetch(
        |limit, offset| {
    crate::sql::query_built(&format!(
        "with today as (select (now() at time zone 'Europe/Rome')::date as d)
         select x.*, count(*) over () as total from (
         {CARD_SELECT} where ($1::uuid is null or c.affiliation_body_id = $1) and ($2::uuid is null or c.season_id = $2)
           and ($3::date is null or $3 between c.valid_from and c.valid_to)
           and concat_ws(' ', p.first_name, p.last_name, c.card_number) ilike all($4::text[])
           and ($5::text is null or c.card_type = $5)
           and case $6::text when 'valid' then (select d from today) between c.valid_from and c.valid_to
                             when 'expired' then c.valid_to < (select d from today)
                             when 'future' then c.valid_from > (select d from today) else true end
           and ($7::date is null or c.valid_to >= $7)
           and ($8::date is null or c.valid_to <= $8)
           and ($9::bool is null or (c.card_number is null) = $9)) x
         order by {order}
         limit $10 offset $11"
    ))
    .bind(q.affiliation_body_id)
    .bind(q.season_id)
    .bind(q.valid_on.map(to_naive))
    .bind(crate::actions::persons::search_words(q.q.as_deref()))
    .bind(card_type)
    .bind(validity)
    .bind(q.valid_to_from.map(to_naive))
    .bind(q.valid_to_to.map(to_naive))
    .bind(q.without_number)
    .bind(limit)
    .bind(offset)
        },
        |r: &Counted| r.total,
    )
    .await?;
    Ok(Json(
        page.wrap(rows.into_iter().map(|r| r.row).collect(), total),
    ))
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
    // SQL: `distinct` sui tipi di tessera, che il builder non fa
    let rows: Vec<(String,)> = crate::sql::query(
        "select distinct card_type from card
         where affiliation_body_id = $1 and card_type is not null order by 1",
    )
    .bind(q.affiliation_body_id)
    .all()
    .await?;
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

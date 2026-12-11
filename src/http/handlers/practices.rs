//! Pratiche (analisi §17.8): servizi a terzi, sponsor, patrocini, contributi pubblici, con una
//! controparte, un importo, gli stati del loro tipo e l'incasso.

use crate::http::Query;
use crate::http::Valid;
use crate::sql::Fetch as _;
use chrono::NaiveDate;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use laravel::model::{create, update};

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{self, PracticePolicy};
use crate::pagination::{FilterChoice, PageQuery};
use crate::support::time::to_naive;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::PracticeInvalid(why.into())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Practice {
    pub id: Uuid,
    pub practice_type_id: Uuid,
    pub type_name: String,
    pub public_grant: bool,
    pub legal_entity_id: Uuid,
    /// La controparte, persona o organizzazione.
    pub party_id: Option<Uuid>,
    /// `person` o `organization`.
    pub party_kind: Option<String>,
    pub party_name: Option<String>,
    /// Vuota se la controparte è una persona.
    pub organization_id: Option<Uuid>,
    /// Il nome della controparte (anche se è una persona).
    pub organization_name: Option<String>,
    pub title: String,
    pub state: String,
    pub amount_cents: Option<i64>,
    pub due_on: Option<NaiveDate>,
    pub received_on: Option<NaiveDate>,
    pub received_cents: Option<i64>,
    pub published: bool,
    pub note: Option<String>,
}

const PRACTICES: &str = "select p.id, p.practice_type_id, coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name,
        t.public_grant, p.legal_entity_id, p.party_id, o.kind as party_kind, o.display_name as party_name,
        p.organization_id, o.display_name as organization_name, p.title,
        p.state, p.amount_cents, p.due_on, p.received_on, p.received_cents, p.published, p.note
     from practice p
     join practice_type t on t.tenant_id = p.tenant_id and t.id = p.practice_type_id
     left join party o on o.tenant_id = p.tenant_id and o.id = p.party_id";

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PracticeQuery {
    /// Solo le pratiche ancora aperte (senza incasso) o con scadenza o incasso nell'anno.
    #[param(nullable)]
    pub year: Option<i32>,
    /// Uno degli stati dei tipi.
    #[param(nullable)]
    pub state: Option<String>,
    #[param(nullable)]
    pub practice_type_id: Option<Uuid>,
    /// Solo i contributi pubblici (o solo gli altri).
    #[param(nullable)]
    pub public_grant: Option<bool>,
    /// Solo di questa controparte.
    #[param(nullable)]
    pub party_id: Option<Uuid>,
    /// Scadenza dal giorno, compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub due_from: Option<laravel::time::civil::Date>,
    /// Scadenza fino al giorno, compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub due_to: Option<laravel::time::civil::Date>,
    /// Importo minimo in centesimi.
    #[param(nullable)]
    pub amount_min: Option<i64>,
    /// Importo massimo in centesimi.
    #[param(nullable)]
    pub amount_max: Option<i64>,
    /// Cerca in oggetto, tipo e controparte (ogni parola).
    #[param(nullable)]
    pub q: Option<String>,
    /// `title`, `party`, `state`, `amount`, `received`; `-` davanti per l'inverso. Predefinito:
    /// le aperte per prime, per scadenza.
    #[param(nullable)]
    pub sort: Option<String>,
}

/// Una pagina delle pratiche, con le scelte dei filtri.
#[derive(Serialize, utoipa::ToSchema)]
pub struct PracticePage {
    pub items: Vec<Practice>,
    /// Pratiche in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// Gli stati usati dalle pratiche, per il filtro.
    pub states: Vec<String>,
    /// I tipi usati dalle pratiche, per nome.
    pub types: Vec<FilterChoice>,
}

/// L'ordine da `?sort=`, sempre chiuso dall'`id`; uno che non c'è è `None`.
fn ordering(sort: Option<&str>) -> Option<&'static str> {
    Some(match sort.unwrap_or_default() {
        "" => "x.received_on is not null, x.due_on nulls last, x.created_at desc, x.id",
        "title" => "lower(x.title), x.id",
        "-title" => "lower(x.title) desc, x.id",
        "party" => "lower(x.party_name) nulls last, lower(x.title), x.id",
        "-party" => "lower(x.party_name) desc nulls last, lower(x.title), x.id",
        "state" => "x.state, lower(x.title), x.id",
        "-state" => "x.state desc, lower(x.title), x.id",
        "amount" => "x.amount_cents nulls last, x.id",
        "-amount" => "x.amount_cents desc nulls last, x.id",
        "received" => "x.received_on nulls last, x.id",
        "-received" => "x.received_on desc nulls last, x.id",
        _ => return None,
    })
}

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: Practice,
    total: i64,
}

/// Le pratiche a pagine, coi filtri e l'ordine delle colonne. Permesso `practice.manage`.
#[utoipa::path(get, path = "/practices", tag = "practices", params(PracticeQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = PracticePage),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro o un ordine che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<PracticeQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<PracticePage>> {
    current.authorize(PracticePolicy::manage, ()).await?;
    let order = ordering(q.sort.as_deref()).ok_or_else(|| {
        laravel::abort_with(laravel::http::StatusCode::BAD_REQUEST, "request.invalid")
    })?;
    let locale = &current.tenant.default_locale;
    // SQL: nomi da tipo e controparte, filtri facoltativi, conteggio a finestra, ordine da un elenco fisso
    let (rows, total) = page
        .fetch(
            |limit, offset| {
                crate::sql::query_built(&format!(
                    "select x.*, count(*) over () as total from (
           select q.*, p.created_at from ({PRACTICES} where p.deleted_at is null) q
           join practice p on p.id = q.id) x
         where ($2::int is null or x.received_on is null
                or extract(year from x.received_on) = $2 or extract(year from x.due_on) = $2)
           and ($3::text is null or x.state = $3)
           and ($4::uuid is null or x.practice_type_id = $4)
           and ($5::bool is null or x.public_grant = $5)
           and ($6::uuid is null or x.party_id = $6)
           and ($7::date is null or x.due_on >= $7)
           and ($8::date is null or x.due_on <= $8)
           and ($9::bigint is null or x.amount_cents >= $9)
           and ($10::bigint is null or x.amount_cents <= $10)
           and concat_ws(' ', x.title, x.type_name, x.party_name) ilike all($11::text[])
         order by {order}
         limit $12 offset $13"
                ))
                .bind(locale)
                .bind(q.year)
                .bind(q.state.as_deref().filter(|s| !s.is_empty()))
                .bind(q.practice_type_id)
                .bind(q.public_grant)
                .bind(q.party_id)
                .bind(q.due_from.map(to_naive))
                .bind(q.due_to.map(to_naive))
                .bind(q.amount_min)
                .bind(q.amount_max)
                .bind(crate::actions::persons::search_words(q.q.as_deref()))
                .bind(limit)
                .bind(offset)
            },
            |r: &Counted| r.total,
        )
        .await?;
    // SQL: stati e tipi distinti delle pratiche, per i filtri
    let states: Vec<String> = crate::sql::query(
        "select distinct state from practice where deleted_at is null order by state",
    )
    .scalar_all()
    .await?;
    // SQL: il nome del tipo nella lingua dell'ente
    let types: Vec<FilterChoice> = crate::sql::query(
        "select distinct t.id, coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as name
         from practice p join practice_type t on t.tenant_id = p.tenant_id and t.id = p.practice_type_id
         where p.deleted_at is null order by name, t.id",
    )
    .bind(locale)
    .all()
    .await?;
    Ok(Json(PracticePage {
        items: rows.into_iter().map(|r| r.row).collect(),
        total,
        page: page.page(),
        per_page: page.per_page(),
        states,
        types,
    }))
}

/// Una pratica, per la pagina di modifica. Permesso `practice.manage`.
#[utoipa::path(get, path = "/practices/{practice}", tag = "practices", params(("practice" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Practice), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<Practice>> {
    current.authorize(PracticePolicy::manage, ()).await?;
    // SQL: nomi da tipo e organizzazione, contratto in chrono
    let row = crate::sql::query_built(&format!(
        "{PRACTICES} where p.deleted_at is null and p.id = $2"
    ))
    .bind(&current.tenant.default_locale)
    .bind(id)
    .optional()
    .await?
    .ok_or(AppError::NotFound)?;
    Ok(Json(row))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PracticeInput {
    pub practice_type_id: Uuid,
    pub legal_entity_id: Uuid,
    /// La controparte, persona o organizzazione.
    #[serde(default)]
    pub party_id: Option<Uuid>,
    pub title: String,
    /// Uno degli stati del tipo; senza, il primo.
    pub state: Option<String>,
    pub amount_cents: Option<i64>,
    #[schema(value_type = Option<NaiveDate>)]
    pub due_on: Option<laravel::time::civil::Date>,
    #[schema(value_type = Option<NaiveDate>)]
    pub received_on: Option<laravel::time::civil::Date>,
    pub received_cents: Option<i64>,
    #[serde(default = "crate::support::yes")]
    pub published: bool,
    pub note: Option<String>,
}

/// Controlla la pratica e ne restituisce lo stato (il primo del tipo se manca).
async fn checked(p: &PracticeInput) -> Result<String, AppError> {
    if p.title.trim().is_empty() {
        return Err(invalid("oggetto"));
    }
    if p.received_on.is_some() != p.received_cents.is_some() {
        return Err(invalid("data e importo dell'incasso vanno insieme"));
    }
    if p.amount_cents.is_some_and(|a| a < 0) || p.received_cents.is_some_and(|a| a < 0) {
        return Err(invalid("importo"));
    }
    // SQL: gli stati sono un jsonb, che il query builder non legge in un `Vec`
    let states: Vec<String> = crate::sql::query("select states from practice_type where id = $1")
        .bind(p.practice_type_id)
        .scalar_optional::<crate::sql::Jsonb<Vec<String>>>()
        .await?
        .ok_or_else(|| invalid("tipo"))?
        .0;
    match &p.state {
        None => Ok(states[0].clone()),
        Some(s) if states.contains(s) => Ok(s.clone()),
        Some(s) => Err(invalid(format!("stato {s}"))),
    }
}

/// Una nuova pratica. Permesso `practice.manage`.
#[utoipa::path(post, path = "/practices", tag = "practices", request_body = PracticeInput,
    security(("session" = [])), responses((status = 201, body = Saved), (status = 400, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Valid(p): Valid<PracticeInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(PracticePolicy::manage, ()).await?;
    let st = checked(&p).await?;
    let party = crate::actions::parties::pair(p.party_id).await?;
    let id = create!(models::Practice {
        practice_type_id: p.practice_type_id,
        legal_entity_id: p.legal_entity_id,
        organization_id: party.organization_id,
        person_id: party.person_id,
        title: p.title.trim(),
        state: st,
        amount_cents: p.amount_cents,
        due_on: p.due_on,
        received_on: p.received_on,
        received_cents: p.received_cents,
        published: p.published,
        note: p.note.filter(|n| !n.trim().is_empty()),
        created_by_account_id: current.id,
    })
    .await?
    .id;
    Ok(Created(Saved { id }))
}

/// Modifica una pratica (stato, incasso, pubblicazione). Permesso `practice.manage`.
#[utoipa::path(put, path = "/practices/{practice}", tag = "practices", params(("practice" = Uuid, Path)),
    request_body = PracticeInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(p): Valid<PracticeInput>,
) -> laravel::Result<NoContent> {
    current.authorize(PracticePolicy::manage, ()).await?;
    let st = checked(&p).await?;
    let party = crate::actions::parties::pair(p.party_id).await?;
    use models::Practice;
    let done = update!(Practice::query().filter(Practice::id.eq(id) & Practice::is_kept()) {
        practice_type_id: p.practice_type_id,
        legal_entity_id: p.legal_entity_id,
        organization_id: party.organization_id,
        person_id: party.person_id,
        title: p.title.trim(),
        state: st,
        amount_cents: p.amount_cents,
        due_on: p.due_on,
        received_on: p.received_on,
        received_cents: p.received_cents,
        published: p.published,
        note: p.note.filter(|n| !n.trim().is_empty()),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

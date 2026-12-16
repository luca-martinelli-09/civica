//! Pratiche (analisi §17.8): servizi a terzi, sponsor, patrocini, contributi pubblici, con una
//! controparte, un importo, gli stati del loro tipo e l'incasso.

use crate::http::Query;
use crate::http::Valid;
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

pub use crate::actions::data::practices::{Practice, PracticeQuery};

fn invalid(why: impl Into<String>) -> AppError {
    AppError::PracticeInvalid(why.into())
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
    let order = crate::actions::data::practices::ordering(q.sort.as_deref()).ok_or_else(|| {
        laravel::abort_with(laravel::http::StatusCode::BAD_REQUEST, "request.invalid")
    })?;
    let locale = &current.tenant.default_locale;
    let (items, total) = crate::actions::data::practices::page(&q, &page, locale, order).await?;
    let states = crate::actions::data::practices::states().await?;
    let types = crate::actions::data::practices::types(locale).await?;
    Ok(Json(PracticePage {
        items,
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
    let row = crate::actions::data::practices::find(&current.tenant.default_locale, id)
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
    let states = crate::actions::data::practices::type_states(p.practice_type_id)
        .await?
        .ok_or_else(|| invalid("tipo"))?;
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

/// Elimina una pratica: sparisce da elenchi e trasparenza. Permesso `practice.manage`.
#[utoipa::path(delete, path = "/practices/{practice}", tag = "practices", params(("practice" = Uuid, Path)),
    security(("session" = [])), responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(PracticePolicy::manage, ()).await?;
    use models::Practice;
    let done = update!(Practice::query().filter(Practice::id.eq(id) & Practice::is_kept()) {
        deleted_at: laravel::now().timestamp(),
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

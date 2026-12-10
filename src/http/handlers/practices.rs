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
}

/// Le pratiche. Permesso `practice.manage`.
#[utoipa::path(get, path = "/practices", tag = "practices", params(PracticeQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Practice>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<PracticeQuery>,
) -> laravel::Result<Json<Vec<Practice>>> {
    current.authorize(PracticePolicy::manage, ()).await?;
    // SQL: nomi da tipo e organizzazione, ordine con `nulls last`, contratto in chrono
    let rows = crate::sql::query_built(&format!(
        "{PRACTICES} where p.deleted_at is null
           and ($2::int is null or p.received_on is null
                or extract(year from p.received_on) = $2 or extract(year from p.due_on) = $2)
         order by p.received_on is not null, p.due_on nulls last, p.created_at desc"
    ))
    .bind(&current.tenant.default_locale)
    .bind(q.year)
    .all()
    .await?;
    Ok(Json(rows))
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
    /// La controparte, persona o organizzazione; in alternativa la vecchia `organization_id`.
    #[serde(default)]
    pub party_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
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
    let party = crate::actions::parties::pair(p.party_id, p.organization_id).await?;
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
    let party = crate::actions::parties::pair(p.party_id, p.organization_id).await?;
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

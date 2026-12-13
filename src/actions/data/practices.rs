//! Le query di `http::handlers::practices`.

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::pagination::{FilterChoice, PageQuery};
use crate::sql::Fetch as _;
use crate::support::time::to_naive;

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

/// L'ordine da `?sort=`, sempre chiuso dall'`id`; uno che non c'è è `None`.
pub fn ordering(sort: Option<&str>) -> Option<&'static str> {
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

/// Una pagina delle pratiche coi filtri, nell'ordine dato (da `ordering`), col numero di tutte.
pub async fn page(
    q: &PracticeQuery,
    page: &PageQuery,
    locale: &str,
    order: &str,
) -> laravel::Result<(Vec<Practice>, i64)> {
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
    Ok((rows.into_iter().map(|r| r.row).collect(), total))
}

/// Gli stati usati dalle pratiche.
pub async fn states() -> laravel::Result<Vec<String>> {
    // SQL: stati e tipi distinti delle pratiche, per i filtri
    crate::sql::query("select distinct state from practice where deleted_at is null order by state")
        .scalar_all()
        .await
}

/// I tipi usati dalle pratiche, per nome.
pub async fn types(locale: &str) -> laravel::Result<Vec<FilterChoice>> {
    // SQL: il nome del tipo nella lingua dell'ente
    crate::sql::query(
        "select distinct t.id, coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as name
         from practice p join practice_type t on t.tenant_id = p.tenant_id and t.id = p.practice_type_id
         where p.deleted_at is null order by name, t.id",
    )
    .bind(locale)
    .all()
    .await
}

/// Una pratica non eliminata, se c'è.
pub async fn find(locale: &str, id: Uuid) -> laravel::Result<Option<Practice>> {
    // SQL: nomi da tipo e organizzazione, contratto in chrono
    crate::sql::query_built(&format!(
        "{PRACTICES} where p.deleted_at is null and p.id = $2"
    ))
    .bind(locale)
    .bind(id)
    .optional()
    .await
}

/// Gli stati del tipo di pratica, se il tipo c'è.
pub async fn type_states(type_id: Uuid) -> laravel::Result<Option<Vec<String>>> {
    // SQL: gli stati sono un jsonb, che il query builder non legge in un `Vec`
    let states = crate::sql::query("select states from practice_type where id = $1")
        .bind(type_id)
        .scalar_optional::<crate::sql::Jsonb<Vec<String>>>()
        .await?;
    Ok(states.map(|s| s.0))
}

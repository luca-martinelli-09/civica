//! Le letture delle prenotazioni (`http::handlers::bookings`): una, quelle di un periodo e la
//! pagina della segreteria con filtri e ordine.

use uuid::Uuid;

use crate::actions::bookings::{Booking, bookings_sql, clean_tags};
use crate::error::AppError;
use crate::pagination::PageQuery;
use crate::sql::Fetch as _;
use crate::support::time::to_utc;

/// Una prenotazione, coi nomi nella lingua dell'ente.
pub async fn find(locale: &str, id: Uuid) -> Result<Option<Booking>, AppError> {
    // SQL: la query delle prenotazioni (addebiti, quote e partecipanti in jsonb, text[])
    Ok(
        crate::sql::query_built(&format!("{} where b.id = $2", bookings_sql()))
            .bind(locale)
            .bind(id)
            .optional()
            .await?,
    )
}

/// I tag della prenotazione, puliti.
pub async fn set_tags(id: Uuid, tags: &[String]) -> Result<(), AppError> {
    // SQL: `tags` è un jsonb, che il query builder non lega
    crate::sql::query("update booking set tags = $2 where id = $1")
        .bind(id)
        .bind(serde_json::json!(clean_tags(tags)))
        .exec()
        .await?;
    Ok(())
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListQuery {
    #[param(value_type = DateTime<Utc>)]
    pub from: laravel::time::Timestamp,
    #[param(value_type = DateTime<Utc>)]
    pub to: laravel::time::Timestamp,
    #[param(nullable)]
    pub space_id: Option<Uuid>,
    /// Solo di questa persona (e la segreteria vede tutti).
    #[param(nullable)]
    pub person_id: Option<Uuid>,
    /// Anche le annullate e le rifiutate.
    #[serde(default)]
    pub closed: bool,
    /// Solo degli spazi di questa tipologia.
    #[param(nullable)]
    pub kind: Option<String>,
    /// Solo con questo tag, della prenotazione o dello spazio.
    #[param(nullable)]
    pub tag: Option<String>,
}

/// Le prenotazioni del periodo coi filtri; `people` al posto di `person_id` per più persone.
pub async fn between(
    locale: &str,
    q: &ListQuery,
    people: Option<Vec<Uuid>>,
) -> Result<Vec<Booking>, AppError> {
    // SQL: la query delle prenotazioni, coi tag (jsonb) di prenotazione e spazio
    Ok(crate::sql::query_built(&format!(
        "{} where b.starts_at < $3 and b.ends_at > $2 and ($4::uuid is null or b.space_id = $4)
                      and ($5::uuid[] is null or b.person_id = any($5)) and ($6 or b.status not in ('cancelled', 'rejected'))
                      and ($7::text is null or s.kind = $7)
                      and ($8::text is null or b.tags @> jsonb_build_array($8::text) or s.tags @> jsonb_build_array($8::text))
         order by b.starts_at",
        bookings_sql()
    ))
    .bind(locale)
    .bind(to_utc(q.from))
    .bind(to_utc(q.to))
    .bind(q.space_id)
    .bind(people.or(q.person_id.map(|p| vec![p])))
    .bind(q.closed)
    .bind(&q.kind)
    .bind(q.tag.as_deref().map(|t| t.trim().to_lowercase())).all()
    .await?)
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PagedQuery {
    #[param(value_type = DateTime<Utc>)]
    pub from: laravel::time::Timestamp,
    #[param(value_type = DateTime<Utc>)]
    pub to: laravel::time::Timestamp,
    #[param(nullable)]
    pub space_id: Option<Uuid>,
    /// Solo degli spazi di questa tipologia.
    #[param(nullable)]
    pub kind: Option<String>,
    /// Solo con questo tag, della prenotazione o dello spazio.
    #[param(nullable)]
    pub tag: Option<String>,
    /// `active` (predefinito), `closed` (annullate e rifiutate) o `all`.
    #[param(nullable)]
    pub status: Option<String>,
    /// Tutte le quote pagate (o no).
    #[param(nullable)]
    pub paid: Option<bool>,
    /// Entrate col codice (o no).
    #[param(nullable)]
    pub checked_in: Option<bool>,
    /// Filtri chiesti vuoti, coi nomi separati da virgola: `tag` (né la prenotazione né lo spazio ne ha).
    #[param(nullable)]
    pub empty: Option<String>,
    /// Cerca in persona e spazio (ogni parola).
    #[param(nullable)]
    pub q: Option<String>,
    /// `when` (predefinito), `space`, `person`, `status`; `-` davanti per l'inverso.
    #[param(nullable)]
    pub sort: Option<String>,
}

/// Una pagina delle prenotazioni del periodo, con le scelte dei filtri.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct BookingPage {
    pub items: Vec<Booking>,
    /// Prenotazioni in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// Le tipologie degli spazi prenotati nel periodo.
    pub kinds: Vec<String>,
    /// I tag di prenotazioni e spazi del periodo.
    pub tags: Vec<String>,
}

/// L'ordine da `?sort=`, sempre chiuso dall'`id`; uno che non c'è è `None`.
fn ordering(sort: Option<&str>) -> Option<&'static str> {
    Some(match sort.unwrap_or_default() {
        "" | "when" => "x.starts_at, x.id",
        "-when" => "x.starts_at desc, x.id",
        "space" => "lower(x.space_name), x.starts_at, x.id",
        "-space" => "lower(x.space_name) desc, x.starts_at, x.id",
        "person" => "lower(x.person_name), x.starts_at, x.id",
        "-person" => "lower(x.person_name) desc, x.starts_at, x.id",
        "status" => "x.status, x.starts_at, x.id",
        "-status" => "x.status desc, x.starts_at, x.id",
        _ => return None,
    })
}

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: Booking,
    total: i64,
}

/// Una pagina delle prenotazioni del periodo, con filtri, ordine e scelte dei filtri.
pub async fn page(locale: &str, q: &PagedQuery, page: &PageQuery) -> laravel::Result<BookingPage> {
    crate::actions::ledger::one_of(q.status.as_deref(), &["active", "closed", "all"])?;
    let order = ordering(q.sort.as_deref()).ok_or_else(|| {
        laravel::abort_with(laravel::http::StatusCode::BAD_REQUEST, "request.invalid")
    })?;
    let status = q
        .status
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("active");
    let tag = q
        .tag
        .as_deref()
        .map(|t| t.trim().to_lowercase())
        .filter(|t| !t.is_empty());
    let empty = crate::pagination::empty_filters(q.empty.as_deref(), &["tag"])?;
    let (from, to) = (to_utc(q.from), to_utc(q.to));
    // SQL: la query delle prenotazioni del periodo, filtri sulle sue colonne, conteggio a finestra
    let (rows, total) = page
    .fetch(
        |limit, offset| {
    crate::sql::query_built(&format!(
        "select x.*, count(*) over () as total from (
           {} where b.starts_at < $3 and b.ends_at > $2) x
         where ($4::uuid is null or x.space_id = $4)
           and ($5::text is null or x.space_kind = $5)
           and ($6::text is null or x.tags @> jsonb_build_array($6::text) or x.space_tags @> jsonb_build_array($6::text))
           and ($7 = 'all' or ($7 = 'closed') = (x.status in ('cancelled', 'rejected')))
           and ($8::bool is null or x.paid = $8)
           and ($9::bool is null or $9 = (x.checked_in_at is not null))
           and concat_ws(' ', x.person_name, x.space_name) ilike all($10::text[])
           and ('tag' <> all($13::text[]) or (x.tags || x.space_tags) = '[]'::jsonb)
         order by {order}
         limit $11 offset $12",
        bookings_sql()
    ))
    .bind(locale)
    .bind(from)
    .bind(to)
    .bind(q.space_id)
    .bind(q.kind.as_deref().filter(|k| !k.is_empty()))
    .bind(tag.clone())
    .bind(status)
    .bind(q.paid)
    .bind(q.checked_in)
    .bind(crate::actions::persons::search_words(q.q.as_deref()))
    .bind(limit)
    .bind(offset)
    .bind(empty.clone())
        },
        |r: &Counted| r.total,
    )
    .await?;
    // SQL: tipologie e tag (jsonb) distinti del periodo, per i filtri
    let (kinds, tags): (Vec<String>, Vec<String>) = crate::sql::query(
        "select coalesce((select jsonb_agg(distinct s.kind order by s.kind) from booking b
                          join space s on s.tenant_id = b.tenant_id and s.id = b.space_id
                          where b.starts_at < $2 and b.ends_at > $1), '[]'),
                coalesce((select jsonb_agg(distinct t order by t) from booking b
                          join space s on s.tenant_id = b.tenant_id and s.id = b.space_id,
                          jsonb_array_elements_text(b.tags || s.tags) t
                          where b.starts_at < $2 and b.ends_at > $1), '[]')",
    )
    .bind(from)
    .bind(to)
    .one::<(
        crate::sql::Jsonb<Vec<String>>,
        crate::sql::Jsonb<Vec<String>>,
    )>()
    .await
    .map(|(k, t)| (k.0, t.0))?;
    Ok(BookingPage {
        items: rows.into_iter().map(|r| r.row).collect(),
        total,
        page: page.page(),
        per_page: page.per_page(),
        kinds,
        tags,
    })
}

/// I tag già usati nell'ente, sulle prenotazioni e sugli spazi, in ordine: i suggerimenti del campo.
pub async fn tags() -> Result<Vec<String>, AppError> {
    // SQL: i tag sono jsonb, da aprire con jsonb_array_elements_text
    let (tags,): (crate::sql::Jsonb<Vec<String>>,) = crate::sql::query(
        "select coalesce(jsonb_agg(distinct t order by t), '[]')
           from (select jsonb_array_elements_text(tags) t from booking
                 union select jsonb_array_elements_text(tags) from space) x",
    )
    .one()
    .await?;
    Ok(tags.0)
}

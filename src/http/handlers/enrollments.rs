//! Tutte le iscrizioni dell'ente, indipendentemente dall'offerta: la vista «Iscritti».

use crate::http::Query;
use crate::sql::Fetch as _;
use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::persons::like_escape;
use crate::auth::CurrentAccount;
use crate::models::EnrollmentPolicy;
use crate::pagination::{Page, PageQuery};

/// Quanto chiede e quanto ha incassato ogni iscrizione: le rate vive dei suoi addebiti vivi.
/// Si aggancia come `left join lateral ({MONEY}) m on true` a una query su `enrollment e`.
pub const MONEY: &str = "select coalesce(sum(s.amount_cents), 0)::bigint as due_cents,
        coalesce(sum(s.paid_cents), 0)::bigint as paid_cents,
        coalesce(sum(greatest(s.open_cents, 0)), 0)::bigint as open_cents,
        coalesce(bool_or(s.status = 'overdue'), false) as overdue
     from charge c
     join installment i on i.tenant_id = c.tenant_id and i.charge_id = c.id and i.cancelled_at is null
     join installment_status s on s.tenant_id = i.tenant_id and s.id = i.id
     where c.tenant_id = e.tenant_id and c.enrollment_id = e.id and c.cancelled_at is null";

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct EnrollmentRow {
    pub id: Uuid,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub offer_id: Uuid,
    pub offer_name: String,
    pub status: String,
    pub channel: String,
    pub participant_category: Option<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    /// Etichette delle scelte.
    pub choices: Vec<String>,
    /// Dovuto, pagato e ancora da pagare, in centesimi.
    pub due_cents: i64,
    pub paid_cents: i64,
    pub open_cents: i64,
    /// Almeno una rata scaduta e non pagata.
    pub overdue: bool,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EnrollmentsQuery {
    /// Cerca nel nome e cognome dell'iscritto.
    pub q: Option<String>,
    /// Stati separati da virgola (es. `active,trial`); assente = tutti.
    pub status: Option<String>,
    pub offer: Option<Uuid>,
    /// La stagione dell'offerta.
    pub season: Option<Uuid>,
    /// Solo chi ha ancora qualcosa da pagare (`open`) o una rata scaduta (`overdue`).
    pub payment: Option<String>,
}

/// Iscrizioni di tutte le offerte, per cognome; gli add-on compaiono come iscrizioni a sé.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/enrollments", tag = "offers", params(EnrollmentsQuery, PageQuery),
    security(("session" = [])), responses((status = 200, body = Page<EnrollmentRow>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<EnrollmentsQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Page<EnrollmentRow>>> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    let statuses: Option<Vec<String>> = q.status.as_deref().map(|s| {
        s.split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    });
    let words: Vec<String> =
        q.q.as_deref()
            .unwrap_or_default()
            .split_whitespace()
            .map(|w| format!("%{}%", like_escape(w)))
            .collect();
    // SQL: dovuto e pagato da sottoquery laterale sulle rate, filtri facoltativi, conteggio a finestra
    let rows: Vec<Counted> = crate::sql::query_built(&format!(
        "select e.id, e.person_id, p.first_name, p.last_name, e.offer_id,
                coalesce(o.name_i18n ->> $1, o.name_i18n ->> 'it') as offer_name,
                e.status, e.channel, e.participant_category, e.created_at,
                coalesce((select array_agg(coalesce(c.label_i18n ->> $1, c.label_i18n ->> 'it') order by x.offer_option_choice_id)
                          from enrollment_option x
                          join offer_option_choice c on c.tenant_id = x.tenant_id and c.id = x.offer_option_choice_id
                          where x.enrollment_id = e.id and x.removed_at is null), '{{}}') as choices,
                m.due_cents, m.paid_cents, m.open_cents, m.overdue, count(*) over () as total
         from enrollment e
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id and p.deleted_at is null
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         left join lateral ({MONEY}) m on true
         where ($2::text[] is null or e.status = any($2))
           and ($3::uuid is null or e.offer_id = $3)
           and ($4::uuid is null or o.season_id = $4)
           and (p.first_name || ' ' || p.last_name) ilike all($5::text[])
           and case $6::text when 'open' then m.open_cents > 0 when 'overdue' then m.overdue else true end
         order by lower(p.last_name), lower(p.first_name), offer_name, e.id
         limit $7 offset $8"
    ))
    .bind(&current.tenant.default_locale)
    .bind(statuses)
    .bind(q.offer)
    .bind(q.season)
    .bind(words)
    .bind(q.payment)
    .bind(page.limit())
    .bind(page.offset())
    .all()
    .await?;
    let total = rows.first().map_or(0, |r| r.total);
    Ok(Json(
        page.wrap(rows.into_iter().map(|r| r.row).collect(), total),
    ))
}

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: EnrollmentRow,
    total: i64,
}

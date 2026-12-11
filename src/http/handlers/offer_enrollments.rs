//! Iscrizioni di un'offerta: l'elenco e l'iscrizione allo sportello.

use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::http::{Created, Json};
use laravel::prelude::{Authorizable as _, Params};

use chrono::{DateTime, NaiveDateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::enrollments::{EnrollInput, EnrollOutcome, enroll};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::enrollments::{FLAGS, LESSON, MONEY};
use crate::models::EnrollmentPolicy;

/// Iscrive una persona allo sportello. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/offers/{offer}/enrollments", tag = "offers", params(("offer" = Uuid, Path)),
    request_body = EnrollInput, security(("session" = [])),
    responses((status = 201, body = EnrollOutcome),
              (status = 400, body = ErrorBody, description = "`enrollment.choices_invalid` (con `detail`), `enrollment.requirement_failed` (con `detail`), `enrollment.window_closed`"),
              (status = 409, body = ErrorBody, description = "`enrollment.already_enrolled`, `offer.full`, `offer.closed`")))]
pub async fn store(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    Valid(input): Valid<EnrollInput>,
) -> laravel::Result<Created<EnrollOutcome>> {
    current.authorize(EnrollmentPolicy::write, ()).await?;
    let outcome = enroll(&current, offer, &input).await?;
    Ok(Created(outcome))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Enrollment {
    pub id: Uuid,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub status: String,
    pub channel: String,
    pub participant_category: Option<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub waitlisted_at: Option<DateTime<Utc>>,
    /// Scadenza del posto offerto dalla lista d'attesa.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub place_offered_until: Option<DateTime<Utc>>,
    /// Add-on vivi di questa iscrizione (nomi delle offerte).
    pub addons: Vec<String>,
    /// Etichette delle scelte.
    pub choices: Vec<String>,
    /// Le stesse scelte, per modificarle.
    pub choice_ids: Vec<Uuid>,
    /// Dovuto, pagato e ancora da pagare, in centesimi.
    pub due_cents: i64,
    pub paid_cents: i64,
    pub open_cents: i64,
    /// Almeno una rata scaduta e non pagata.
    pub overdue: bool,
    /// Chi insegna: l'insegnante assegnato, o quelli degli orari dell'offerta.
    pub teacher_ids: Vec<Uuid>,
    pub teacher_name: Option<String>,
    /// Giorni della settimana delle lezioni (1 = lunedì).
    pub weekdays: Vec<i32>,
    /// Prima lezione dell'assegnazione in corso, in ora locale, con durata e ripetizione.
    pub lesson_at: Option<NaiveDateTime>,
    pub lesson_minutes: Option<i32>,
    pub lesson_rrule: Option<String>,
    pub minor: bool,
    /// Socio in regola di almeno un'entità.
    pub member: bool,
    pub city: Option<String>,
    /// Cosa manca: `certificate`, `consents`, `kit`, `signature`.
    pub missing: Vec<String>,
}

/// Iscrizioni di un'offerta: prima chi ha il posto, poi la lista d'attesa in ordine.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}/enrollments", tag = "offers", params(("offer" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Enrollment>)))]
pub async fn index(
    current: CurrentAccount,
    offer: crate::models::Offer,
) -> laravel::Result<Json<Vec<Enrollment>>> {
    let offer = offer.id;
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    // SQL: dovuto, insegnante e mancanze dalle sottoquery laterali, add-on e scelte come array (`array`, `array_agg`) di sottoquery correlate
    let rows = crate::sql::query_built(&format!(
        "select e.id, e.person_id, p.first_name, p.last_name, e.status, e.channel, e.participant_category,
                e.created_at, e.waitlisted_at, e.place_offered_until,
                array(select coalesce(ao.name_i18n ->> $2, ao.name_i18n ->> 'it') from enrollment ae
                      join offer ao on ao.tenant_id = ae.tenant_id and ao.id = ae.offer_id
                      where ae.parent_enrollment_id = e.id
                        and ae.status not in ('withdrawn', 'rejected', 'transferred')) as addons,
                coalesce((select array_agg(coalesce(c.label_i18n ->> $2, c.label_i18n ->> 'it') order by o.sort, c.sort)
                          from enrollment_option x
                          join offer_option_choice c on c.tenant_id = x.tenant_id and c.id = x.offer_option_choice_id
                          join offer_option o on o.tenant_id = c.tenant_id and o.id = c.offer_option_id
                          where x.enrollment_id = e.id and x.removed_at is null), '{{}}') as choices,
                array(select x.offer_option_choice_id from enrollment_option x
                      where x.enrollment_id = e.id and x.removed_at is null) as choice_ids,
                m.due_cents, m.paid_cents, m.open_cents, m.overdue,
                t.teacher_ids, t.teacher_name, t.weekdays, t.lesson_at, t.lesson_minutes, t.lesson_rrule,
                f.minor, f.member, p.city, f.missing
         from enrollment e join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         left join lateral ({MONEY}) m on true
         left join lateral ({LESSON}) t on true
         left join lateral ({FLAGS}) f on true
         where e.offer_id = $1
         order by e.status = 'waitlisted', e.status in ('withdrawn', 'rejected', 'transferred'),
                  e.waitlisted_at, p.last_name, p.first_name"
    ))
    .bind(offer)
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(rows))
}

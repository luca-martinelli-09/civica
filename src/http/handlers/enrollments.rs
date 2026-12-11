//! Tutte le iscrizioni dell'ente, indipendentemente dall'offerta: la vista «Iscritti», e il
//! dettaglio di un'iscrizione.

use crate::http::Query;
use crate::sql::Fetch as _;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::actions::enrollments::{RequirementCheck, requirement_checks};
use crate::actions::persons::like_escape;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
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

/// Chi insegna e quando, per un'iscrizione `e`: l'assegnazione in corso (lezioni individuali),
/// altrimenti gli orari dell'offerta (lezioni di gruppo). Come `left join lateral ({LESSON}) t on true`.
/// shortcut: il giorno è quello della prima lezione, non tutti i `BYDAY` della regola; da
/// allargare se un'assegnazione avrà più giorni a settimana.
pub const LESSON: &str = "select coalesce(a.ids, s.ids, '{}') as teacher_ids,
        coalesce(a.name, s.names) as teacher_name,
        coalesce(a.days, s.days, '{}') as weekdays,
        a.dtstart as lesson_at, a.minutes as lesson_minutes, a.rrule as lesson_rrule
     from (select 1) one
     left join lateral (
        select array[x.staff_person_id] as ids, tp.first_name || ' ' || tp.last_name as name,
               case when x.dtstart is not null then array[extract(isodow from x.dtstart)::int] end as days,
               x.dtstart, x.duration_minutes as minutes, x.rrule
        from assignment x join person tp on tp.tenant_id = x.tenant_id and tp.id = x.staff_person_id
        where x.tenant_id = e.tenant_id and x.enrollment_id = e.id
          and (x.valid_to is null or x.valid_to >= (now() at time zone 'Europe/Rome')::date)
        order by x.valid_from > (now() at time zone 'Europe/Rome')::date, x.valid_from desc
        limit 1) a on true
     left join lateral (
        select array_agg(distinct sc.staff_person_id) filter (where sc.staff_person_id is not null) as ids,
               string_agg(distinct sp.first_name || ' ' || sp.last_name, ', ') as names,
               array_agg(distinct extract(isodow from sc.dtstart)::int) as days
        from offer_schedule sc
        left join person sp on sp.tenant_id = sc.tenant_id and sp.id = sc.staff_person_id
        where sc.tenant_id = e.tenant_id and sc.offer_id = e.offer_id) s on true";

/// Minorenne, socio e cosa manca all'iscrizione `e` della persona `p`. Come
/// `left join lateral ({FLAGS}) f on true`.
/// shortcut: il certificato è un documento valido di un tipo «dati sanitari»; i consensi sono le
/// informative in vigore dei tipi obbligatori con l'ultimo atto non concesso (senza le firme dei due
/// tutori né la versione); da legare ai requisiti dell'offerta se servirà più precisione.
pub const FLAGS: &str = "select
        p.birth_date is not null
          and p.birth_date > (now() at time zone 'Europe/Rome')::date - interval '18 years' as minor,
        exists (select 1 from membership ms
                join membership_status_rule r on r.tenant_id = ms.tenant_id and r.legal_entity_id = ms.legal_entity_id
                     and r.code = ms.status_code and (r.membership_type_id is null or r.membership_type_id = ms.membership_type_id)
                where ms.tenant_id = e.tenant_id and ms.person_id = e.person_id and ms.ended_on is null
                  and r.counts_as_member) as member,
        array_remove(array[
          case when exists (select 1 from document_type dt where dt.tenant_id = e.tenant_id and dt.active and dt.privacy_class = 'special')
                and not exists (select 1 from person_document d
                                join document_type dt on dt.tenant_id = d.tenant_id and dt.id = d.document_type_id
                                where d.tenant_id = e.tenant_id and d.person_id = e.person_id and dt.privacy_class = 'special'
                                  and d.status <> 'rejected'
                                  and (d.expires_on is null or d.expires_on >= (now() at time zone 'Europe/Rome')::date))
               then 'certificate' end,
          case when exists (select 1 from notice n
                            where n.tenant_id = e.tenant_id and n.published_at is not null and n.retired_at is null
                              and (n.kind in (select k.code from consent_kind k where k.tenant_id = e.tenant_id and k.required and k.archived_at is null)
                                   or (n.kind in ('privacy', 'regulation')
                                       and not exists (select 1 from consent_kind k where k.tenant_id = e.tenant_id and k.code = n.kind)))
                              and not coalesce((select c.granted from consent c
                                                join notice n2 on n2.tenant_id = c.tenant_id and n2.id = c.notice_id
                                                where c.tenant_id = e.tenant_id and c.person_id = e.person_id
                                                  and n2.legal_entity_id = n.legal_entity_id and n2.kind = n.kind
                                                order by c.recorded_at desc limit 1), false))
               then 'consents' end,
          case when e.status in ('active', 'trial', 'suspended')
                and exists (select 1 from offer ko join asset_category kc on kc.tenant_id = ko.tenant_id and ko.loan_kit ? kc.code
                            where ko.tenant_id = e.tenant_id and ko.id = e.offer_id
                              and not exists (select 1 from asset_loan l
                                              left join asset a on a.tenant_id = l.tenant_id and a.id = l.asset_id
                                              left join asset_stock st on st.tenant_id = l.tenant_id and st.id = l.asset_stock_id
                                              where l.tenant_id = e.tenant_id and l.person_id = e.person_id and l.returned_on is null
                                                and coalesce(a.asset_category_id, st.asset_category_id) = kc.id))
               then 'kit' end,
          case when e.status = 'pending_signature' then 'signature' end], null) as missing";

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

/// Le colonne di `EnrollmentRow` su `enrollment e`, `person p`, `offer o` e i laterali `m`, `t`,
/// `f`; `$1` è la lingua.
const ROW: &str = "e.id, e.person_id, p.first_name, p.last_name, e.offer_id,
        coalesce(o.name_i18n ->> $1, o.name_i18n ->> 'it') as offer_name,
        e.status, e.channel, e.participant_category, e.created_at,
        coalesce((select array_agg(coalesce(c.label_i18n ->> $1, c.label_i18n ->> 'it') order by x.offer_option_choice_id)
                  from enrollment_option x
                  join offer_option_choice c on c.tenant_id = x.tenant_id and c.id = x.offer_option_choice_id
                  where x.enrollment_id = e.id and x.removed_at is null), '{}') as choices,
        m.due_cents, m.paid_cents, m.open_cents, m.overdue,
        t.teacher_ids, t.teacher_name, t.weekdays, t.lesson_at, t.lesson_minutes, t.lesson_rrule,
        f.minor, f.member, p.city, f.missing";

/// Da dove si leggono le colonne di `ROW`.
const FROM: &str = "from enrollment e
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id";

#[derive(
    Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::prelude::Enum, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PaymentFilter {
    /// Nessun residuo da pagare.
    Settled,
    /// Ancora qualcosa da pagare.
    Open,
    /// Almeno una rata scaduta.
    Overdue,
}

#[derive(
    Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::prelude::Enum, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MissingFilter {
    Certificate,
    Consents,
    Kit,
    Signature,
}

#[derive(
    Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::prelude::Enum, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ChannelFilter {
    Online,
    Desk,
    Import,
}

/// L'ordine dell'elenco: `-` davanti per il decrescente.
#[derive(
    Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::prelude::Enum, utoipa::ToSchema,
)]
pub enum EnrollmentSort {
    #[serde(rename = "name")]
    Name,
    #[serde(rename = "-name")]
    NameDesc,
    #[serde(rename = "offer")]
    Offer,
    #[serde(rename = "-offer")]
    OfferDesc,
    #[serde(rename = "since")]
    Since,
    #[serde(rename = "-since")]
    SinceDesc,
    #[serde(rename = "open")]
    Open,
    #[serde(rename = "-open")]
    OpenDesc,
}

impl EnrollmentSort {
    /// Sempre chiuso da `e.id`, per un ordine stabile fra le pagine.
    fn sql(self) -> &'static str {
        match self {
            Self::Name => "lower(p.last_name), lower(p.first_name), offer_name, e.id",
            Self::NameDesc => "lower(p.last_name) desc, lower(p.first_name) desc, offer_name, e.id",
            Self::Offer => "offer_name, lower(p.last_name), lower(p.first_name), e.id",
            Self::OfferDesc => "offer_name desc, lower(p.last_name), lower(p.first_name), e.id",
            Self::Since => "e.created_at, e.id",
            Self::SinceDesc => "e.created_at desc, e.id",
            Self::Open => "m.open_cents, lower(p.last_name), e.id",
            Self::OpenDesc => "m.open_cents desc, lower(p.last_name), e.id",
        }
    }
}

/// Il nome dell'enum nel contratto, per il confronto in SQL.
fn code<T: Serialize>(v: Option<T>) -> Option<String> {
    v.and_then(|v| serde_json::to_value(v).ok())
        .and_then(|j| j.as_str().map(str::to_owned))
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
    /// Il tipo dell'offerta.
    pub offer_type: Option<Uuid>,
    /// La sezione dell'offerta.
    pub section: Option<Uuid>,
    /// Lo stato dei pagamenti dell'iscrizione.
    #[param(nullable, inline)]
    pub payment: Option<PaymentFilter>,
    /// Residuo da pagare, da (centesimi, compreso).
    pub open_min: Option<i64>,
    /// Residuo da pagare, fino a (centesimi, compreso).
    pub open_max: Option<i64>,
    /// L'insegnante assegnato o degli orari dell'offerta.
    pub teacher: Option<Uuid>,
    /// Giorno delle lezioni, da 1 (lunedì) a 7.
    pub weekday: Option<i32>,
    /// Una scelta fra le opzioni dell'offerta.
    pub choice: Option<Uuid>,
    /// Scelte separate da virgola: fra scelte della stessa opzione basta una, di opzioni diverse
    /// servono tutte. Una scelta che l'ente non ha è un 400.
    pub choices: Option<String>,
    /// Scelte che l'iscrizione non ha, separate da virgola: solo iscrizioni dell'offerta
    /// dell'opzione.
    pub no_choices: Option<String>,
    /// Offerte add-on (id) che l'iscrizione ha, vive, separate da virgola: servono tutte.
    pub addons: Option<String>,
    /// Offerte add-on che l'iscrizione non ha, separate da virgola: solo iscrizioni delle offerte
    /// che le propongono.
    pub no_addons: Option<String>,
    #[param(nullable, inline)]
    pub channel: Option<ChannelFilter>,
    /// Iscritti dal giorno (italiano), compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    /// Iscritti fino al giorno (italiano), compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
    /// Solo minorenni (`true`) o maggiorenni (`false`).
    pub minor: Option<bool>,
    /// Categoria del partecipante.
    pub category: Option<String>,
    /// Solo soci in regola (`true`) o non soci (`false`).
    pub member: Option<bool>,
    /// Cosa manca all'iscrizione.
    #[param(nullable, inline)]
    pub missing: Option<MissingFilter>,
    /// Comune di residenza (uguale, senza maiuscole).
    pub city: Option<String>,
    /// Ordine; predefinito `name`.
    #[param(nullable, inline)]
    pub sort: Option<EnrollmentSort>,
}

/// Iscrizioni di tutte le offerte, per cognome; gli add-on compaiono come iscrizioni a sé.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/enrollments", tag = "offers", params(EnrollmentsQuery, PageQuery),
    security(("session" = [])),
    responses((status = 200, body = Page<EnrollmentRow>),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<EnrollmentsQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<Page<EnrollmentRow>>> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    if q.weekday.is_some_and(|d| !(1..=7).contains(&d)) {
        return Err(laravel::abort_with(
            StatusCode::BAD_REQUEST,
            "request.invalid",
        ));
    }
    let choices = uuid_list(q.choices.as_deref())?;
    let no_choices = uuid_list(q.no_choices.as_deref())?;
    let addons = uuid_list(q.addons.as_deref())?;
    let no_addons = uuid_list(q.no_addons.as_deref())?;
    known_options(
        &[&choices[..], &no_choices[..]].concat(),
        &[&addons[..], &no_addons[..]].concat(),
    )
    .await?;
    // `?status=` vuoto è nessun filtro, non «nessuno stato»
    let statuses: Option<Vec<String>> = q
        .status
        .as_deref()
        .map(|s| {
            s.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .filter(|v| !v.is_empty());
    let words: Vec<String> =
        q.q.as_deref()
            .unwrap_or_default()
            .split_whitespace()
            .map(|w| format!("%{}%", like_escape(w)))
            .collect();
    let text = |v: Option<String>| v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
    let order = q.sort.unwrap_or(EnrollmentSort::Name).sql();
    // SQL: dovuto, insegnante e mancanze da sottoquery laterali, filtri facoltativi, conteggio a
    // finestra; l'ordine viene da un elenco fisso (`EnrollmentSort`)
    let (rows, total) = page
    .fetch(
        |limit, offset| {
    crate::sql::query_built(&format!(
        "select {ROW}, count(*) over () as total
         {FROM}
         left join lateral ({MONEY}) m on true
         left join lateral ({LESSON}) t on true
         left join lateral ({FLAGS}) f on true
         where p.deleted_at is null
           and ($2::text[] is null or e.status = any($2))
           and ($3::uuid is null or e.offer_id = $3)
           and ($4::uuid is null or o.season_id = $4)
           and (p.first_name || ' ' || p.last_name) ilike all($5::text[])
           and case $6::text when 'open' then m.open_cents > 0 when 'overdue' then m.overdue
                             when 'settled' then m.open_cents = 0 else true end
           and ($9::uuid is null or o.offer_type_id = $9)
           and ($10::uuid is null or o.section_id = $10)
           and ($11::bigint is null or m.open_cents >= $11)
           and ($12::bigint is null or m.open_cents <= $12)
           and ($13::uuid is null or $13 = any(t.teacher_ids))
           and ($14::int is null or $14 = any(t.weekdays))
           and ($15::uuid is null or exists (select 1 from enrollment_option x where x.enrollment_id = e.id
                                             and x.offer_option_choice_id = $15 and x.removed_at is null))
           and ($16::text is null or e.channel = $16)
           and ($17::date is null or ((e.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date >= $17)
           and ($18::date is null or ((e.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date <= $18)
           and ($19::bool is null or f.minor = $19)
           and ($20::text is null or e.participant_category = $20)
           and ($21::bool is null or f.member = $21)
           and ($22::text is null or $22 = any(f.missing))
           and ($23::text is null or lower(p.city) = lower($23))
           and not exists (select 1 from offer_option_choice c where c.id = any($24)
                           and not exists (select 1 from offer_option_choice c2
                                           join enrollment_option x on x.tenant_id = c2.tenant_id
                                                and x.offer_option_choice_id = c2.id
                                           where c2.offer_option_id = c.offer_option_id and c2.id = any($24)
                                             and x.enrollment_id = e.id and x.removed_at is null))
           and not exists (select 1 from offer_option_choice c
                           join offer_option oo on oo.tenant_id = c.tenant_id and oo.id = c.offer_option_id
                           where c.id = any($25)
                             and (oo.offer_id <> e.offer_id
                                  or exists (select 1 from enrollment_option x where x.enrollment_id = e.id
                                             and x.offer_option_choice_id = c.id and x.removed_at is null)))
           and not exists (select 1 from unnest($26::uuid[]) a(id)
                           where not exists (select 1 from enrollment ad where ad.parent_enrollment_id = e.id
                                             and ad.offer_id = a.id
                                             and ad.status not in ('withdrawn', 'rejected', 'transferred')))
           and not exists (select 1 from unnest($27::uuid[]) a(id)
                           where not exists (select 1 from offer_addon oa where oa.offer_id = e.offer_id
                                             and oa.addon_offer_id = a.id)
                              or exists (select 1 from enrollment ad where ad.parent_enrollment_id = e.id
                                         and ad.offer_id = a.id
                                         and ad.status not in ('withdrawn', 'rejected', 'transferred')))
         order by {order}
         limit $7 offset $8"
    ))
    .bind(&current.tenant.default_locale)
    .bind(statuses.clone())
    .bind(q.offer)
    .bind(q.season)
    .bind(words.clone())
    .bind(code(q.payment))
    .bind(limit)
    .bind(offset)
    .bind(q.offer_type)
    .bind(q.section)
    .bind(q.open_min)
    .bind(q.open_max)
    .bind(q.teacher)
    .bind(q.weekday)
    .bind(q.choice)
    .bind(code(q.channel))
    .bind(q.from.map(crate::support::time::to_naive))
    .bind(q.to.map(crate::support::time::to_naive))
    .bind(q.minor)
    .bind(text(q.category.clone()))
    .bind(q.member)
    .bind(code(q.missing))
    .bind(text(q.city.clone()))
    .bind(choices.clone())
    .bind(no_choices.clone())
    .bind(addons.clone())
    .bind(no_addons.clone())
        },
        |r: &Counted| r.total,
    )
    .await?;
    Ok(Json(
        page.wrap(rows.into_iter().map(|r| r.row).collect(), total),
    ))
}

/// Un elenco di uuid separati da virgola; uno che non si legge è un 400.
fn uuid_list(raw: Option<&str>) -> laravel::Result<Vec<Uuid>> {
    raw.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            s.parse()
                .map_err(|_| laravel::abort_with(StatusCode::BAD_REQUEST, "request.invalid"))
        })
        .collect()
}

/// Le scelte e gli add-on dei filtri devono esistere nell'ente (la RLS nasconde gli altri).
async fn known_options(choices: &[Uuid], addons: &[Uuid]) -> laravel::Result<()> {
    if choices.is_empty() && addons.is_empty() {
        return Ok(());
    }
    // SQL: quanti degli id chiesti ci sono, contati senza doppioni
    let (found_c, found_a): (i64, i64) = crate::sql::query(
        "select (select count(*) from offer_option_choice where id = any($1)),
                (select count(distinct addon_offer_id) from offer_addon where addon_offer_id = any($2))",
    )
    .bind(choices)
    .bind(addons)
    .one()
    .await?;
    let distinct = |v: &[Uuid]| v.iter().collect::<std::collections::HashSet<_>>().len() as i64;
    if found_c != distinct(choices) || found_a != distinct(addons) {
        return Err(laravel::abort_with(
            StatusCode::BAD_REQUEST,
            "request.invalid",
        ));
    }
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: EnrollmentRow,
    total: i64,
}

/// Un'altra iscrizione collegata: la principale di un add-on, gli add-on, l'origine di un trasferimento.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct EnrollmentRef {
    pub id: Uuid,
    pub offer_id: Uuid,
    pub offer_name: String,
    pub status: String,
}

/// Una scelta in corso, con l'opzione a cui appartiene.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ChosenChoice {
    pub id: Uuid,
    pub option: String,
    pub choice: String,
    /// Supplemento (o riduzione) della scelta.
    pub price_cents: i64,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct EnrollmentSuspensionRow {
    pub id: Uuid,
    pub starts_on: NaiveDate,
    pub ends_on: Option<NaiveDate>,
    pub reason: String,
    /// `shift`, `due`, `reduce`.
    pub effect: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub resumed_at: Option<DateTime<Utc>>,
}

/// Le presenze registrate per uno stato del registro.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AttendanceCount {
    pub status: String,
    /// L'etichetta dello stato nel tipo di offerta, se c'è.
    pub label: Option<String>,
    pub count: i64,
}

/// I dati dell'iscrizione che l'elenco non porta.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct EnrollmentFacts {
    pub offer_type_name: Option<String>,
    /// `group`, `individual`, `shifts`, `membership`.
    pub delivery: Option<String>,
    pub season_id: Option<Uuid>,
    pub season_code: Option<String>,
    pub section_name: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub activated_at: Option<DateTime<Utc>>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub waitlisted_at: Option<DateTime<Utc>>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub place_offered_until: Option<DateTime<Utc>>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub withdrawn_at: Option<DateTime<Utc>>,
    pub withdrawal_reason: Option<String>,
    pub ended_on: Option<NaiveDate>,
    pub promo_code: Option<String>,
    /// Chi l'ha registrata, se dallo sportello.
    pub enrolled_by: Option<String>,
    pub birth_date: Option<NaiveDate>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct EnrollmentDetail {
    pub enrollment: EnrollmentRow,
    pub facts: EnrollmentFacts,
    pub choices: Vec<ChosenChoice>,
    /// La principale, se è un add-on.
    pub parent: Option<EnrollmentRef>,
    pub addons: Vec<EnrollmentRef>,
    pub transferred_from: Option<EnrollmentRef>,
    pub requirements: Vec<RequirementCheck>,
    /// Le categorie del kit ancora da consegnare.
    pub kit_missing: Vec<String>,
    pub suspensions: Vec<EnrollmentSuspensionRow>,
    pub attendance: Vec<AttendanceCount>,
    /// Gli addebiti dell'iscrizione (anche annullati), da mostrare con i pagamenti della persona.
    pub charge_ids: Vec<Uuid>,
}

/// Le iscrizioni collegate a questa: `filter` è un pezzo fisso di questo file su `r`.
async fn related(
    filter: &str,
    locale: &str,
    key: Option<Uuid>,
) -> laravel::Result<Vec<EnrollmentRef>> {
    if key.is_none() {
        return Ok(vec![]);
    }
    // SQL: col nome dell'offerta nella lingua
    crate::sql::query_built(&format!(
        "select r.id, r.offer_id, coalesce(o.name_i18n ->> $1, o.name_i18n ->> 'it') as offer_name, r.status
         from enrollment r join offer o on o.tenant_id = r.tenant_id and o.id = r.offer_id
         where {filter} order by r.created_at"
    ))
    .bind(locale)
    .bind(key)
    .all()
    .await
}

/// Un'iscrizione con ciò che la riguarda: offerta, insegnante, scelte, requisiti, kit,
/// sospensioni, presenze e addebiti. Permesso `person.read`.
#[utoipa::path(get, path = "/enrollments/{enrollment}", tag = "offers", params(("enrollment" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = EnrollmentDetail),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`"),
              (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    enrollment: crate::models::Enrollment,
) -> laravel::Result<Json<EnrollmentDetail>> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    let id = enrollment.id;
    // SQL: la stessa riga dell'elenco, con le sottoquery laterali
    let row: EnrollmentRow = crate::sql::query_built(&format!(
        "select {ROW} {FROM}
         left join lateral ({MONEY}) m on true
         left join lateral ({LESSON}) t on true
         left join lateral ({FLAGS}) f on true
         where e.id = $2"
    ))
    .bind(locale)
    .bind(id)
    .one()
    .await?;
    // SQL: nomi nella lingua dai jsonb di tipo e sezione, chi l'ha registrata dall'account
    let facts: EnrollmentFacts = crate::sql::query(
        "select coalesce(ty.name_i18n ->> $1, ty.name_i18n ->> 'it') as offer_type_name, ty.delivery,
                o.season_id, se.code as season_code,
                coalesce(sc.name_i18n ->> $1, sc.name_i18n ->> 'it', sc.code) as section_name,
                e.activated_at, e.waitlisted_at, e.place_offered_until, e.withdrawn_at, e.withdrawal_reason,
                e.ended_on, e.promo_code,
                (select bp.first_name || ' ' || bp.last_name from account ac
                 join person bp on bp.tenant_id = ac.tenant_id and bp.id = ac.person_id
                 where ac.id = e.enrolled_by_account_id) as enrolled_by,
                p.birth_date
         from enrollment e
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         join section sc on sc.tenant_id = o.tenant_id and sc.id = o.section_id
         left join offer_type ty on ty.tenant_id = o.tenant_id and ty.id = o.offer_type_id
         left join season se on se.tenant_id = o.tenant_id and se.id = o.season_id
         where e.id = $2",
    )
    .bind(locale)
    .bind(id)
    .one()
    .await?;
    // SQL: scelte in corso con l'etichetta dell'opzione, nell'ordine dell'offerta
    let choices: Vec<ChosenChoice> = crate::sql::query(
        "select c.id, coalesce(op.label_i18n ->> $1, op.label_i18n ->> 'it') as option,
                coalesce(c.label_i18n ->> $1, c.label_i18n ->> 'it') as choice, c.price_cents
         from enrollment_option x
         join offer_option_choice c on c.tenant_id = x.tenant_id and c.id = x.offer_option_choice_id
         join offer_option op on op.tenant_id = c.tenant_id and op.id = c.offer_option_id
         where x.enrollment_id = $2 and x.removed_at is null
         order by op.sort, c.sort",
    )
    .bind(locale)
    .bind(id)
    .all()
    .await?;
    let parent = related("r.id = $2", locale, enrollment.parent_enrollment_id)
        .await?
        .pop();
    let transferred_from = related(
        "r.id = $2",
        locale,
        enrollment.transferred_from_enrollment_id,
    )
    .await?
    .pop();
    let addons = related("r.parent_enrollment_id = $2", locale, Some(id)).await?;
    // SQL: le categorie del kit senza una consegna aperta, come in `offer_loan_kits::pending`
    let kit_missing: Vec<String> = crate::sql::query(
        "select coalesce(c.name_i18n ->> $1, c.name_i18n ->> 'it')
         from enrollment e
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         join asset_category c on c.tenant_id = o.tenant_id and o.loan_kit ? c.code
         where e.id = $2
           and not exists (
               select 1 from asset_loan l
               left join asset a on a.tenant_id = l.tenant_id and a.id = l.asset_id
               left join asset_stock s on s.tenant_id = l.tenant_id and s.id = l.asset_stock_id
               where l.person_id = e.person_id and l.returned_on is null
                 and coalesce(a.asset_category_id, s.asset_category_id) = c.id)
         order by c.code",
    )
    .bind(locale)
    .bind(id)
    .scalar_all()
    .await?;
    let suspensions: Vec<EnrollmentSuspensionRow> = crate::sql::query(
        "select id, starts_on, ends_on, reason, effect, resumed_at from enrollment_suspension
         where enrollment_id = $1 order by starts_on desc, created_at desc",
    )
    .bind(id)
    .all()
    .await?;
    // SQL: presenze della persona alle lezioni dell'offerta per stato, con l'etichetta dal jsonb del tipo
    let attendance: Vec<AttendanceCount> = crate::sql::query(
        "select a.status,
                (select st ->> 'label' from offer o
                 join offer_type ty on ty.tenant_id = o.tenant_id and ty.id = o.offer_type_id
                 cross join jsonb_array_elements(coalesce(ty.attendance_states, '[]')) st
                 where o.id = e.offer_id and st ->> 'code' = a.status limit 1) as label,
                count(*) as count
         from enrollment e
         join occurrence oc on oc.tenant_id = e.tenant_id and oc.offer_id = e.offer_id
         join attendance a on a.tenant_id = oc.tenant_id and a.occurrence_id = oc.id and a.person_id = e.person_id
         where e.id = $1
         group by e.offer_id, a.status order by count(*) desc, a.status",
    )
    .bind(id)
    .all()
    .await?;
    let charge_ids: Vec<Uuid> =
        crate::sql::query("select id from charge where enrollment_id = $1 order by created_at, id")
            .bind(id)
            .scalar_all()
            .await?;
    let requirements = requirement_checks(locale, &enrollment).await?;
    Ok(Json(EnrollmentDetail {
        enrollment: row,
        facts,
        choices,
        parent,
        addons,
        transferred_from,
        requirements,
        kit_missing,
        suspensions,
        attendance,
        charge_ids,
    }))
}

/// I valori che i filtri delle iscrizioni propongono, presi dai dati.
#[derive(Serialize, utoipa::ToSchema)]
pub struct EnrollmentFacets {
    /// Chi insegna: assegnati alle iscrizioni, negli orari o fra gli insegnanti delle offerte.
    pub teachers: Vec<crate::http::handlers::offer_teachers::Teacher>,
    /// Le categorie di partecipante usate nelle iscrizioni.
    pub categories: Vec<String>,
    /// I comuni degli iscritti.
    pub cities: Vec<String>,
    /// Le opzioni delle offerte con iscrizioni, con le loro scelte.
    pub options: Vec<FacetOption>,
    /// Gli add-on proposti dalle offerte con iscrizioni.
    pub addons: Vec<FacetAddon>,
}

/// Un'opzione di un'offerta, per il filtro delle scelte.
#[derive(Serialize, utoipa::ToSchema)]
pub struct FacetOption {
    pub id: Uuid,
    pub offer_id: Uuid,
    pub offer_name: String,
    pub label: String,
    pub choices: Vec<FacetChoice>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FacetChoice {
    pub id: Uuid,
    pub label: String,
}

/// Un add-on proposto da un'offerta.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FacetAddon {
    pub offer_id: Uuid,
    pub offer_name: String,
    pub addon_offer_id: Uuid,
    pub name: String,
}

#[derive(sqlx::FromRow)]
struct ChoiceFacetRow {
    option_id: Uuid,
    offer_id: Uuid,
    offer_name: String,
    option: String,
    id: Uuid,
    label: String,
}

/// I valori dei filtri delle iscrizioni: insegnanti, categorie, comuni, opzioni e add-on delle
/// offerte. Permesso `person.read`.
#[utoipa::path(get, path = "/enrollments/facets", tag = "offers", security(("session" = [])),
    responses((status = 200, body = EnrollmentFacets),
              (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn facets(current: CurrentAccount) -> laravel::Result<Json<EnrollmentFacets>> {
    current.authorize(EnrollmentPolicy::view_any, ()).await?;
    // SQL: `union` delle tre provenienze degli insegnanti, per nome
    let teachers: Vec<(Uuid, String)> = crate::sql::query(
        "select p.id, p.first_name || ' ' || p.last_name from person p
         where p.id in (select staff_person_id from assignment
                        union select staff_person_id from offer_schedule where staff_person_id is not null
                        union select person_id from offer_teacher)
         order by lower(p.last_name), lower(p.first_name), p.id",
    )
    .all()
    .await?;
    let categories: Vec<String> = crate::sql::query(
        "select distinct participant_category from enrollment
         where participant_category is not null and participant_category <> '' order by 1",
    )
    .scalar_all()
    .await?;
    // SQL: comuni scritti in modi diversi valgono come uno (`lower`), si mostra la prima in ordine
    let cities: Vec<String> = crate::sql::query(
        "select min(trim(p.city)) from enrollment e
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         where nullif(trim(p.city), '') is not null
         group by lower(trim(p.city)) order by 1",
    )
    .scalar_all()
    .await?;
    let locale = &current.tenant.default_locale;
    // SQL: le scelte delle opzioni delle offerte con almeno un'iscrizione, in ordine di offerta,
    // opzione e scelta
    let rows: Vec<ChoiceFacetRow> = crate::sql::query(
        "select oo.id as option_id, o.id as offer_id,
                coalesce(o.name_i18n ->> $1, o.name_i18n ->> 'it') as offer_name,
                coalesce(oo.label_i18n ->> $1, oo.label_i18n ->> 'it') as option,
                c.id, coalesce(c.label_i18n ->> $1, c.label_i18n ->> 'it') as label
         from offer o
         join offer_option oo on oo.tenant_id = o.tenant_id and oo.offer_id = o.id
         join offer_option_choice c on c.tenant_id = oo.tenant_id and c.offer_option_id = oo.id
         where exists (select 1 from enrollment e where e.offer_id = o.id)
         order by offer_name, o.id, oo.sort, oo.id, c.sort, c.id",
    )
    .bind(locale)
    .all()
    .await?;
    let mut options: Vec<FacetOption> = Vec::new();
    for r in rows {
        if options.last().is_none_or(|o| o.id != r.option_id) {
            options.push(FacetOption {
                id: r.option_id,
                offer_id: r.offer_id,
                offer_name: r.offer_name,
                label: r.option,
                choices: Vec::new(),
            });
        }
        if let Some(o) = options.last_mut() {
            o.choices.push(FacetChoice {
                id: r.id,
                label: r.label,
            });
        }
    }
    let addons: Vec<FacetAddon> = crate::sql::query(
        "select o.id as offer_id, coalesce(o.name_i18n ->> $1, o.name_i18n ->> 'it') as offer_name,
                ad.id as addon_offer_id, coalesce(ad.name_i18n ->> $1, ad.name_i18n ->> 'it') as name
         from offer_addon oa
         join offer o on o.tenant_id = oa.tenant_id and o.id = oa.offer_id
         join offer ad on ad.tenant_id = oa.tenant_id and ad.id = oa.addon_offer_id
         where exists (select 1 from enrollment e where e.offer_id = o.id)
         order by offer_name, o.id, name, ad.id",
    )
    .bind(locale)
    .all()
    .await?;
    Ok(Json(EnrollmentFacets {
        teachers: teachers
            .into_iter()
            .map(
                |(person_id, name)| crate::http::handlers::offer_teachers::Teacher {
                    person_id,
                    name,
                },
            )
            .collect(),
        categories,
        cities,
        options,
        addons,
    }))
}

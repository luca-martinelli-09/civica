//! Prenotazioni degli spazi (analisi M9, F7): orari liberi dalle fasce di apertura, tariffa della
//! fascia, prenotazione trattenuta durante il pagamento e confermata quando l'addebito è pagato.
//! Lo spazio si occupa subito in `space_occupation`: fra due richieste per lo stesso orario passa
//! una sola, perché decide il vincolo di esclusione del database. Le trattenute non pagate
//! decadono (worker) e liberano lo spazio.

use crate::State;
use axum::Json;
use axum::extract::{Path, Query};
use axum::http::StatusCode;
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::booking_flow::Via;
use crate::conditions;
use crate::error::{AppError, ErrorBody};
use crate::forms::{Answers, Attendee, ParticipationForm};
use crate::levels::{self, Level, Origin};
use crate::permissions::{PAYMENT_RECORD, STRUCTURE_MANAGE, has};

const DAYS: [&str; 7] = ["mo", "tu", "we", "th", "fr", "sa", "su"];

/// Le tipologie degli spazi, solo per mostrarli.
pub(crate) const KINDS: [&str; 8] = [
    "room",
    "court",
    "museum",
    "tour",
    "event",
    "parking",
    "restaurant",
    "other",
];

pub(crate) fn invalid(why: impl Into<String>) -> AppError {
    AppError::SpaceInvalid(why.into())
}

/// Regole di prenotazione: quelle dello spazio, o del padre, o le predefinite.
#[derive(Serialize, Deserialize, Clone, utoipa::ToSchema)]
pub struct BookingRules {
    /// Minuti in cui l'orario resta trattenuto per pagare.
    #[serde(default = "ten")]
    pub hold_minutes: i64,
    /// Durata di un orario prenotabile.
    #[serde(default = "sixty")]
    pub slot_minutes: i64,
    /// Fino a quanti giorni avanti si prenota.
    #[serde(default = "thirty")]
    pub advance_days: i64,
    /// Fino a quante ore prima chi ha prenotato può annullare.
    #[serde(default = "day")]
    pub cancel_hours: i64,
    /// Ore per pagare quando la quota è divisa: ogni giocatore paga la sua.
    #[serde(default = "day")]
    pub split_hold_hours: i64,
    /// Quanti turni di fila si possono prendere in una prenotazione.
    #[serde(default = "first")]
    pub max_slots: i64,
    /// Prezzo di più turni: `each` (la somma, ognuno con la tariffa della sua fascia), `once`
    /// (una volta sola con la tariffa del primo turno; la formula vede le ore intere) o `formula`
    /// (`run_formula` sulla somma).
    #[serde(default = "each")]
    pub run_pricing: String,
    /// Per `run_pricing = formula`: `base` è la somma dei turni, `booking.slots` quanti sono,
    /// `booking.hours` la durata intera (es. `base * (0.9 if booking.slots >= 3 else 1)`).
    #[serde(default)]
    pub run_formula: Option<String>,
    /// Stato di chi prenota (non la segreteria) quando non deve pagare online: `confirmed` o
    /// `pending` (la conferma la segreteria).
    #[serde(default = "confirmed")]
    pub default_status: String,
    /// Come si può pagare: `online` (trattenuta finché non si paga) e/o `on_site` (sul posto o
    /// in contanti: l'addebito resta aperto).
    #[serde(default = "online")]
    pub payment_methods: Vec<String>,
    /// Sugli orari pieni ci si mette in lista d'attesa.
    #[serde(default)]
    pub waitlist: bool,
    /// Prenotazioni aperte (non ancora finite) per persona in questo spazio; assente = senza
    /// limite. Non vale per la segreteria.
    #[serde(default)]
    pub max_per_person: Option<i64>,
    /// Ore di anticipo minimo per prenotare (la segreteria no).
    #[serde(default)]
    pub min_advance_hours: i64,
    /// Si prenota anche il turno già iniziato, finché non finisce.
    #[serde(default)]
    pub running: bool,
    /// Chi ha prenotato cambia data dal link dell'email fino a queste ore prima; assente = no.
    #[serde(default)]
    pub reschedule_hours: Option<i64>,
}

impl BookingRules {
    /// L'orario `starts_at`–`ends_at` si prenota adesso: entro l'anticipo massimo, dopo quello
    /// minimo (non per la segreteria) o, se ammesso, già iniziato ma non finito.
    pub(crate) fn bookable_at(
        &self,
        starts_at: DateTime<Utc>,
        ends_at: DateTime<Utc>,
        office: bool,
    ) -> bool {
        let now = Utc::now();
        let min = if office { 0 } else { self.min_advance_hours };
        let started = starts_at <= now && ends_at > now;
        let soon = starts_at > now + Duration::hours(min) || (self.running && started);
        soon && starts_at <= now + Duration::days(self.advance_days)
    }
}

fn confirmed() -> String {
    "confirmed".into()
}

fn online() -> Vec<String> {
    vec!["online".into()]
}

fn each() -> String {
    "each".into()
}

fn first() -> i64 {
    1
}

fn ten() -> i64 {
    10
}
fn sixty() -> i64 {
    60
}
fn thirty() -> i64 {
    30
}
fn day() -> i64 {
    24
}

impl Default for BookingRules {
    fn default() -> Self {
        serde_json::from_value(json!({})).expect("predefiniti")
    }
}

pub use crate::space_rates::Rate;
use crate::space_rates::{rate_for, rates_of};

#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct BookingSettings {
    /// `draft` (bozza), `published` (attivo: si prenota), `hidden` (si prenota solo col link
    /// diretto, non compare negli elenchi), `closed` (concluso), `cancelled`.
    #[serde(default = "draft")]
    pub status: String,
    /// La tipologia, solo per mostrarlo: `room`, `court`, `museum`, `tour`, `event`, `parking`,
    /// `restaurant`, `other`.
    #[serde(default = "room")]
    pub kind: String,
    #[serde(default)]
    pub description: Option<String>,
    /// Dove si trova (indirizzo, ritrovo).
    #[serde(default)]
    pub location: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    pub party_min: Option<i32>,
    pub party_max: Option<i32>,
    /// `{ "mo": [["16:00", "22:00"]], … }`.
    #[schema(value_type = Option<Object>)]
    pub opening_hours: Option<Value>,
    /// Proprie dello spazio; assenti = dal padre.
    pub booking_rules: Option<BookingRules>,
    #[serde(default)]
    pub rates: Vec<Rate>,
    /// Campi da compilare quando si prenota, per prenotazione o per partecipante.
    #[serde(default)]
    pub form: ParticipationForm,
    /// Chi prenota: `public` (tutti, anche senza account, dalla pagina pubblica), `registered`
    /// (chi accede al portale) o `members` (i soci dell'ente dello spazio). La segreteria prenota
    /// per chiunque.
    #[serde(default = "registered")]
    pub access: String,
    /// Condizione in più sulla persona per cui si prenota.
    #[schema(value_type = Option<Object>)]
    pub condition: Option<Value>,
    /// Spazio condiviso: più prenotazioni nello stesso orario, fino a questo numero di persone.
    /// Assente = chi prenota ha lo spazio tutto per sé.
    pub shared_capacity: Option<i32>,
    /// Il tariffario con le tariffe a scelta (codice); assente = le tariffe dello spazio.
    #[serde(default)]
    pub price_list: Option<String>,
    /// Periodi di apertura e di chiusura, nell'ordine in cui contano.
    #[serde(default)]
    pub periods: Vec<crate::space_periods::SpacePeriod>,
    /// Nelle festività dell'ente lo spazio è chiuso.
    #[serde(default)]
    pub closed_on_holidays: bool,
    /// Ogni persona della prenotazione ha il suo codice per l'ingresso.
    #[serde(default)]
    pub codes_per_person: bool,
}

fn draft() -> String {
    "draft".into()
}

fn room() -> String {
    "room".into()
}

/// I tag ripuliti: minuscoli, senza spazi ai lati, senza vuoti né doppioni.
pub(crate) fn clean_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for t in tags {
        let t = t.trim().to_lowercase();
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

fn registered() -> String {
    "registered".into()
}

#[derive(sqlx::FromRow)]
struct SettingsRow {
    booking_status: String,
    kind: String,
    description: Option<String>,
    location: Option<String>,
    tags: Vec<String>,
    party_min: Option<i32>,
    party_max: Option<i32>,
    opening_hours: Option<Value>,
    booking_rules: Option<Value>,
    booking_form: sqlx::types::Json<ParticipationForm>,
    booking_access: String,
    booking_condition: Option<Value>,
    shared_capacity: Option<i32>,
    price_list: Option<String>,
    closed_on_holidays: bool,
    codes_per_person: bool,
}

/// Prenotabilità, orari, regole, tariffe e modulo di uno spazio. Permesso `structure.manage`.
#[utoipa::path(get, path = "/spaces/{id}/booking-settings", tag = "bookings", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = BookingSettings), (status = 404, body = ErrorBody)))]
pub async fn settings(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(space): Path<Uuid>,
) -> Result<Json<BookingSettings>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let s: SettingsRow = sqlx::query_as(
        "select booking_status, kind, description, location, tags, party_min, party_max, opening_hours, booking_rules, booking_form, booking_access,
                booking_condition, shared_capacity, (select l.code from price_list l where l.id = space.price_list_id) as price_list,
                closed_on_holidays, codes_per_person
         from space where id = $1",
    )
    .bind(space)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let rates = rates_of(&mut tx, space).await?;
    let periods = crate::space_periods::of_space(&mut tx, space).await?;
    tx.commit().await?;
    Ok(Json(BookingSettings {
        status: s.booking_status,
        kind: s.kind,
        description: s.description,
        location: s.location,
        tags: s.tags,
        party_min: s.party_min,
        party_max: s.party_max,
        opening_hours: s.opening_hours,
        booking_rules: s.booking_rules.and_then(|r| serde_json::from_value(r).ok()),
        rates,
        form: s.booking_form.0,
        access: s.booking_access,
        condition: s.booking_condition,
        shared_capacity: s.shared_capacity,
        price_list: s.price_list,
        periods,
        closed_on_holidays: s.closed_on_holidays,
        codes_per_person: s.codes_per_person,
    }))
}

/// Salva prenotabilità, orari, regole e tariffe dello spazio. Permesso `structure.manage`.
#[utoipa::path(put, path = "/spaces/{id}/booking-settings", tag = "bookings", params(("id" = Uuid, Path)),
    request_body = BookingSettings, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)")))]
pub async fn save_settings(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(space): Path<Uuid>,
    Json(s): Json<BookingSettings>,
) -> Result<StatusCode, AppError> {
    if let Some(hours) = &s.opening_hours {
        hours_ok(hours).map_err(invalid)?;
    }
    s.form.check().map_err(invalid)?;
    if !["draft", "published", "hidden", "closed", "cancelled"].contains(&s.status.as_str()) {
        return Err(invalid("stato"));
    }
    if !KINDS.contains(&s.kind.as_str()) {
        return Err(invalid("tipologia"));
    }
    if !["public", "registered", "members"].contains(&s.access.as_str()) {
        return Err(invalid("chi può prenotare"));
    }
    if let Some(r) = &s.booking_rules {
        if !["each", "once", "formula"].contains(&r.run_pricing.as_str()) {
            return Err(invalid("prezzo di più turni"));
        }
        if r.max_per_person.is_some_and(|n| n < 1)
            || r.min_advance_hours < 0
            || r.reschedule_hours.is_some_and(|h| h < 0)
        {
            return Err(invalid("limite per persona, anticipo minimo o cambio data"));
        }
        if !["confirmed", "pending"].contains(&r.default_status.as_str()) {
            return Err(invalid("stato predefinito"));
        }
        if r.payment_methods.is_empty()
            || r.payment_methods
                .iter()
                .any(|m| !["online", "on_site"].contains(&m.as_str()))
        {
            return Err(invalid("metodi di pagamento"));
        }
    }
    if matches!((s.shared_capacity, s.party_max), (Some(cap), Some(max)) if max > cap) {
        return Err(invalid(
            "le persone di una prenotazione superano i posti condivisi",
        ));
    }
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    if let Some(cond) = &s.condition {
        let catalog = conditions::catalog(&mut tx, &current.tenant.default_locale).await?;
        conditions::validate(cond, &catalog)
            .map_err(|err| invalid(format!("condizione: {} {}", err.path, err.code)))?;
    }
    let may_formula = has(&mut tx, current.id, crate::permissions::RATE_FORMULA).await?;
    crate::space_rates::check(&s.rates, may_formula).map_err(invalid)?;
    if let Some(r) = s
        .booking_rules
        .as_ref()
        .filter(|r| r.run_pricing == "formula")
    {
        let formula = r.run_formula.as_deref().unwrap_or_default();
        if formula.trim().is_empty() {
            return Err(invalid("manca la formula del prezzo di più turni"));
        }
        if !may_formula {
            return Err(invalid("le formule vogliono il permesso rate.formula"));
        }
        crate::price_rules::check_formula(formula, &run_catalog())
            .map_err(|e| invalid(format!("prezzo di più turni: {e}")))?;
    }
    let price_list: Option<Uuid> = match s.price_list.as_deref().filter(|c| !c.is_empty()) {
        Some(code) => Some(
            sqlx::query_scalar("select id from price_list where code = $1")
                .bind(code)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| invalid("tariffario sconosciuto"))?,
        ),
        None => None,
    };
    let done = sqlx::query(
        "update space set booking_status = $2, party_min = $3, party_max = $4, opening_hours = $5, booking_rules = $6,
                          booking_form = $7, booking_access = $8, booking_condition = $9, shared_capacity = $10,
                          price_list_id = $11, closed_on_holidays = $12, kind = $13, description = $14,
                          location = $15, tags = $16, codes_per_person = $17
         where id = $1",
    )
    .bind(space)
    .bind(&s.status)
    .bind(s.party_min)
    .bind(s.party_max)
    .bind(&s.opening_hours)
    .bind(s.booking_rules.as_ref().map(|r| serde_json::to_value(r).expect("json")))
    .bind(sqlx::types::Json(&s.form))
    .bind(&s.access)
    .bind(&s.condition)
    .bind(s.shared_capacity)
    .bind(price_list)
    .bind(s.closed_on_holidays)
    .bind(&s.kind)
    .bind(s.description.as_deref().map(str::trim).filter(|d| !d.is_empty()))
    .bind(s.location.as_deref().map(str::trim).filter(|d| !d.is_empty()))
    .bind(clean_tags(&s.tags))
    .bind(s.codes_per_person)
    .execute(&mut *tx)
    .await
    .map_err(|e| match &e {
        sqlx::Error::Database(db) if db.is_check_violation() => {
            invalid("persone ammesse o posti dello spazio condiviso")
        }
        _ => e.into(),
    })?;
    if done.rows_affected() == 0 {
        return Err(AppError::NotFound);
    }
    crate::space_rates::save(&mut tx, space, &s.rates).await?;
    let lists: Vec<String> = sqlx::query_scalar("select code from price_list")
        .fetch_all(&mut *tx)
        .await?;
    crate::space_periods::check(&s.periods, &lists).map_err(invalid)?;
    crate::space_periods::save(&mut tx, space, &s.periods).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Le fasce di apertura sono giorni noti con coppie di orari in ordine.
pub(crate) fn hours_ok(hours: &Value) -> Result<(), &'static str> {
    let map = hours.as_object().ok_or("orari di apertura")?;
    for (day, bands) in map {
        if !DAYS.contains(&day.as_str()) {
            return Err("giorno degli orari di apertura");
        }
        for band in bands.as_array().ok_or("fasce di apertura")? {
            let parse = |i: usize| {
                band.get(i)
                    .and_then(Value::as_str)
                    .and_then(|t| NaiveTime::parse_from_str(t, "%H:%M").ok())
            };
            match (parse(0), parse(1)) {
                (Some(from), Some(to)) if from < to => {}
                _ => return Err("una fascia va da un'ora a una più tarda"),
            }
        }
    }
    Ok(())
}

/// Regole dello spazio, o del padre, o predefinite.
pub(crate) async fn rules_of(
    conn: &mut PgConnection,
    space: Uuid,
) -> Result<BookingRules, AppError> {
    let (own, parent): (Option<Value>, Option<Value>) = sqlx::query_as(
        "select s.booking_rules, p.booking_rules
         from space s left join space p on p.tenant_id = s.tenant_id and p.id = s.parent_space_id
         where s.id = $1",
    )
    .bind(space)
    .fetch_optional(conn)
    .await?
    .ok_or(AppError::NotFound)?;
    let at = |level| Origin {
        level,
        id: None,
        name: String::new(),
    };
    let value = levels::resolve([(at(Level::ParentSpace), parent), (at(Level::Space), own)]).value;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Slot {
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub free: bool,
    /// Prezzo per una persona (o per l'orario) secondo la tariffa della fascia.
    pub amount_cents: i64,
    pub pricing_mode: Option<String>,
    /// Spazio condiviso: le persone che ci stanno ancora in quell'orario.
    pub places_left: Option<i32>,
    /// Il totale partendo da qui per 1, 2… turni di fila (finché sono attaccati e fino al massimo).
    pub run_cents: Vec<i64>,
    /// Le tariffe a scelta del tariffario di questo turno (della fascia, del periodo o dello
    /// spazio); vuoto = tariffa automatica.
    pub prices: Vec<crate::price_lists::PriceChoice>,
}

/// Un orario: inizio in ora locale, inizio e fine, libero da altro, posti rimasti se condiviso.
pub(crate) type DaySlot = (
    NaiveDateTime,
    DateTime<Utc>,
    DateTime<Utc>,
    bool,
    Option<i32>,
);

/// Gli orari di un giorno dalle fasce di apertura (orario normale, periodi, chiusure e
/// festività), ciascuno con l'inizio in ora locale e la durata della sua fascia; un orario è libero
/// se lo è lo spazio con tutte le sue parti (la palestra intera vuole libere le metà). Nello
/// spazio condiviso non conta l'orario condiviso stesso, ma i posti rimasti.
pub(crate) async fn day_slots(
    conn: &mut PgConnection,
    space: Uuid,
    day: NaiveDate,
    step: i64,
) -> Result<Vec<DaySlot>, AppError> {
    let plan = crate::space_periods::day_plan(&mut *conn, space, day, step).await?;
    let (mut starts, mut minutes, mut caps) = (vec![], vec![], vec![]);
    for band in &plan {
        for at in band.starts(day) {
            starts.push(at);
            minutes.push(band.minutes as i32);
            caps.push(band.capacity);
        }
    }
    Ok(sqlx::query_as(
        "with recursive parts(id) as (select $1::uuid union select x.id from space x join parts on x.parent_space_id = parts.id),
              -- la durata si somma all'istante, non all'ora locale: nella notte del cambio d'ora
              -- un turno dura comunque i suoi minuti
              t as (select u.local_start, u.local_start at time zone 'Europe/Rome' as starts_at,
                           (u.local_start at time zone 'Europe/Rome') + make_interval(mins => u.mins) as ends_at, u.cap
                    from unnest($2::timestamp[], $3::int[], $4::int[]) as u(local_start, mins, cap))
         select t.local_start, t.starts_at, t.ends_at,
                not exists (select 1 from space_occupation o
                            where o.space_id in (select id from parts) and o.period && tstzrange(t.starts_at, t.ends_at)
                              and not (t.cap is not null and o.source = 'shared' and o.source_id = $1)),
                case when t.cap is not null then
                  t.cap - coalesce((select sum(b.party_size) from booking b
                                    where b.space_id = $1 and b.status in ('held', 'pending', 'confirmed')
                                      and tstzrange(b.starts_at, b.ends_at) && tstzrange(t.starts_at, t.ends_at)), 0)::int
                end
         from t
         -- le ore che a marzo non esistono (dalle 2 alle 3) non sono turni
         where (t.starts_at at time zone 'Europe/Rome') = t.local_start
         order by t.local_start",
    )
    .bind(space)
    .bind(&starts)
    .bind(&minutes)
    .bind(&caps)
    .fetch_all(conn)
    .await?)
}

/// Minuti di un turno.
pub(crate) fn minutes_of(slot: &DaySlot) -> i64 {
    (slot.2 - slot.1).num_minutes()
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct DayQuery {
    pub day: NaiveDate,
    /// Persone, per il prezzo (predefinito 1).
    pub party: Option<i32>,
}

/// Orari di un giorno di uno spazio prenotabile, liberi o occupati, col prezzo. Basta l'accesso.
#[utoipa::path(get, path = "/spaces/{id}/slots", tag = "bookings", params(("id" = Uuid, Path), DayQuery),
    security(("session" = [])), responses((status = 200, body = Vec<Slot>)))]
pub async fn slots(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(space): Path<Uuid>,
    Query(q): Query<DayQuery>,
) -> Result<Json<Vec<Slot>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let member = crate::space_rates::is_member(&mut tx, space, current.person_id).await?;
    let office = has(&mut tx, current.id, PAYMENT_RECORD).await?;
    let list = slots_of(&mut tx, space, &q, member, false, office).await?;
    tx.commit().await?;
    Ok(Json(list))
}

/// Gli orari di un giorno col prezzo per il numero di persone.
pub(crate) async fn slots_of(
    conn: &mut PgConnection,
    space: Uuid,
    q: &DayQuery,
    member: bool,
    public: bool,
    office: bool,
) -> Result<Vec<Slot>, AppError> {
    let rules = rules_of(&mut *conn, space).await?;
    let rates = rates_of(&mut *conn, space).await?;
    let party = q.party.unwrap_or(1).max(1);
    let rows = day_slots(&mut *conn, space, q.day, rules.slot_minutes).await?;
    let plan = crate::space_periods::day_plan(&mut *conn, space, q.day, rules.slot_minutes).await?;
    // i tariffari dei turni, letti una volta
    let mut lists: std::collections::HashMap<String, Vec<crate::price_lists::PriceItem>> =
        Default::default();
    for code in plan.iter().filter_map(|b| b.price_list.clone()) {
        if let std::collections::hash_map::Entry::Vacant(e) = lists.entry(code) {
            let items = crate::price_lists::items_of(&mut *conn, e.key()).await?;
            e.insert(items);
        }
    }
    let list_at = |local: NaiveDateTime| {
        crate::space_periods::band_at(&plan, local)
            .and_then(|b| b.price_list.as_ref())
            .and_then(|code| lists.get(code))
    };
    let runs: Vec<Vec<i64>> = (0..rows.len())
        .map(|i| {
            if list_at(rows[i].0).is_some() {
                // col tariffario il totale viene dalle tariffe scelte
                return vec![];
            }
            (1..=rules.max_slots.max(1) as usize)
                .map_while(|n| run_at(&rows, i, n))
                .map(|run| run_price(run, &rates, &rules, party, member).1)
                .collect()
        })
        .collect();
    // i posti presi per tariffa, solo nei turni con tariffe a posti contati
    let mut takens = vec![];
    for slot in &rows {
        let counted =
            list_at(slot.0).is_some_and(|items| items.iter().any(|i| i.capacity.is_some()));
        takens.push(if counted {
            crate::price_lists::taken(&mut *conn, space, slot.1, slot.2, None).await?
        } else {
            Default::default()
        });
    }
    Ok(rows
        .iter()
        .zip(runs)
        .zip(takens)
        .map(|((slot, run_cents), taken)| {
            let &(local, starts_at, ends_at, free, places_left) = slot;
            let facts = crate::space_rates::facts(local, minutes_of(slot), party, member);
            let rate = rate_for(&rates, local, &facts);
            let items = list_at(local);
            Slot {
                starts_at,
                ends_at,
                free: free
                    && rules.bookable_at(starts_at, ends_at, office)
                    && places_left.is_none_or(|l| l >= party),
                amount_cents: match items {
                    Some(items) => items.iter().map(|i| i.amount_cents).min().unwrap_or(0),
                    None => crate::space_rates::price(rate, party, &facts),
                },
                pricing_mode: rate
                    .filter(|_| items.is_none())
                    .map(|r| r.pricing_mode.clone()),
                places_left,
                run_cents,
                prices: items
                    .map(|items| crate::price_lists::choices(items, public, &taken))
                    .unwrap_or_default(),
            }
        })
        .collect())
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct BookableSpace {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub party_min: Option<i32>,
    pub party_max: Option<i32>,
    #[sqlx(json)]
    pub form: ParticipationForm,
    /// `public`, `registered` o `members`.
    pub access: String,
    pub shared_capacity: Option<i32>,
    pub kind: String,
    pub description: Option<String>,
    pub location: Option<String>,
    pub tags: Vec<String>,
    /// Turni di fila che si possono prendere.
    #[sqlx(default)]
    pub max_slots: i64,
    /// `online` e/o `on_site`.
    #[sqlx(default)]
    pub payment_methods: Vec<String>,
    /// Sugli orari pieni ci si mette in lista d'attesa.
    #[sqlx(default)]
    pub waitlist: bool,
    /// Le tariffe a scelta del tariffario dello spazio; vuoto = una tariffa automatica.
    #[sqlx(skip)]
    pub prices: Vec<crate::price_lists::PriceChoice>,
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct OnlySpace {
    /// Solo lo spazio con questo codice: col link diretto si vede anche se è nascosto.
    pub space: Option<String>,
}

/// Gli spazi che si possono prenotare; la segreteria vede anche i nascosti. Basta l'accesso.
#[utoipa::path(get, path = "/bookable-spaces", tag = "bookings", params(OnlySpace), security(("session" = [])),
    responses((status = 200, body = Vec<BookableSpace>)))]
pub async fn bookable(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<OnlySpace>,
) -> Result<Json<Vec<BookableSpace>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let office = has(&mut tx, current.id, PAYMENT_RECORD).await?;
    let rows = bookable_spaces(
        &mut tx,
        &current.tenant.default_locale,
        false,
        q.space.as_deref(),
        office,
    )
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// Gli spazi prenotabili, coi turni di fila ammessi; `public` solo quelli aperti a tutti. I
/// nascosti compaiono solo per la segreteria (`all`) o chiesti per codice (`only`).
pub(crate) async fn bookable_spaces(
    conn: &mut PgConnection,
    locale: &str,
    public: bool,
    only: Option<&str>,
    all: bool,
) -> Result<Vec<BookableSpace>, AppError> {
    let mut rows: Vec<BookableSpace> = sqlx::query_as(
        "select id, code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, party_min, party_max,
                booking_form as form, booking_access as access, shared_capacity, kind, description, location, tags
         from space
         where active and (not $2 or booking_access = 'public') and ($3::text is null or code = $3)
           and (booking_status = 'published' or (booking_status = 'hidden' and ($3::text is not null or $4)))
         order by 2",
    )
    .bind(locale)
    .bind(public)
    .bind(only)
    .bind(all)
    .fetch_all(&mut *conn)
    .await?;
    for r in &mut rows {
        let rules = rules_of(&mut *conn, r.id).await?;
        r.max_slots = rules.max_slots;
        r.payment_methods = rules.payment_methods;
        r.waitlist = rules.waitlist;
        if let Some((_, items)) = crate::price_lists::of_space(&mut *conn, r.id).await? {
            r.prices = crate::price_lists::choices(&items, public, &Default::default());
        }
    }
    Ok(rows)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct BookingInput {
    pub space_id: Uuid,
    pub person_id: Uuid,
    pub starts_at: DateTime<Utc>,
    /// Le tariffe scelte, se lo spazio ha un tariffario: le persone sono la loro somma.
    #[serde(default)]
    pub tickets: Vec<crate::price_lists::TicketLine>,
    #[serde(default = "one")]
    pub party_size: i32,
    /// Gli altri giocatori.
    #[serde(default)]
    pub participants: Vec<crate::booking_shares::ParticipantInput>,
    /// Ognuno paga la sua quota.
    #[serde(default)]
    pub split: bool,
    /// Paga con un ingresso del carnet o con l'abbonamento.
    #[serde(default)]
    pub pass_id: Option<Uuid>,
    /// Risposte ai campi della prenotazione.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub answers: Answers,
    /// Uno per persona, se lo spazio chiede i partecipanti.
    #[serde(default)]
    pub attendees: Vec<Attendee>,
    /// Turni di fila da `starts_at`, fino al massimo delle regole.
    #[serde(default = "one")]
    pub slots: i32,
    /// `online` (predefinito) o `on_site`, tra quelli ammessi dallo spazio.
    #[serde(default)]
    pub payment_method: Option<String>,
    /// In lista d'attesa sull'orario pieno, se lo spazio la ammette.
    #[serde(default)]
    pub waitlist: bool,
}

fn one() -> i32 {
    1
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Booking {
    pub id: Uuid,
    pub space_id: Uuid,
    pub space_name: String,
    pub person_id: Uuid,
    pub person_name: String,
    pub starts_at: DateTime<Utc>,
    pub ends_at: DateTime<Utc>,
    pub party_size: i32,
    /// `held`, `confirmed`, `cancelled`, `no_show`.
    pub status: String,
    pub hold_expires_at: Option<DateTime<Utc>>,
    pub amount_cents: i64,
    /// La rata da pagare, per il pagamento online.
    pub installment_id: Option<Uuid>,
    /// Tutte le quote pagate.
    pub paid: bool,
    /// Quanto resta da pagare dell'addebito di chi prenota (le quote degli altri si pagano a parte).
    pub due_cents: i64,
    #[sqlx(json)]
    pub participants: Vec<crate::booking_shares::Participant>,
    /// Pagata con un ingresso del carnet o con l'abbonamento.
    pub with_pass: bool,
    #[schema(value_type = Object)]
    pub answers: Value,
    #[sqlx(json)]
    pub attendees: Vec<Attendee>,
    /// Le tariffe scelte, se lo spazio ha un tariffario.
    #[sqlx(json)]
    pub tickets: Vec<crate::price_lists::TicketLine>,
    /// Quando è entrata col codice.
    pub checked_in_at: Option<DateTime<Utc>>,
    /// Il codice per l'ingresso e il link (le prenotazioni di prima non ce l'hanno).
    pub code: Option<String>,
    pub tags: Vec<String>,
    /// Tipologia e tag dello spazio, per filtrare.
    pub space_kind: String,
    pub space_tags: Vec<String>,
}

const BOOKINGS: &str = "select b.id, b.space_id, coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it') as space_name,
            b.person_id, concat_ws(' ', p.first_name, p.last_name) as person_name, b.starts_at, b.ends_at,
            b.party_size, b.status, b.hold_expires_at,
            coalesce((select sum(c.list_amount_cents) from charge c where c.id in CHARGES_OF), 0)::bigint as amount_cents,
            (select i.id from installment i where i.charge_id = b.charge_id and i.cancelled_at is null order by i.seq limit 1) as installment_id,
            not exists (select 1 from charge c where c.id in CHARGES_OF and not PAID) as paid,
            coalesce((select sum(i.amount_cents - coalesce((select sum(pa.amount_cents) from payment_allocation pa
                        join payment y on y.tenant_id = pa.tenant_id and y.id = pa.payment_id
                        where pa.installment_id = i.id and y.status not in ('failed', 'cancelled')), 0))
                      from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
                      where i.charge_id = b.charge_id and i.cancelled_at is null and c.cancelled_at is null), 0)::bigint as due_cents,
            coalesce((select jsonb_agg(jsonb_build_object('person_id', x.id, 'name', concat_ws(' ', x.first_name, x.last_name),
                        'share_cents', c.list_amount_cents, 'paid', c.id is null or PAID) order by x.last_name)
                      from booking_participant bp join person x on x.tenant_id = bp.tenant_id and x.id = bp.person_id
                      left join charge c on c.tenant_id = bp.tenant_id and c.id = bp.share_charge_id
                      where bp.booking_id = b.id), '[]') as participants,
            exists (select 1 from pass_use u where u.booking_id = b.id) as with_pass,
            b.answers, b.attendees, coalesce(b.rate_applied -> 'lines', '[]') as tickets, b.checked_in_at, b.code, b.tags,
            s.kind as space_kind, s.tags as space_tags
     from booking b
     join space s on s.tenant_id = b.tenant_id and s.id = b.space_id
     join person p on p.tenant_id = b.tenant_id and p.id = b.person_id";

/// La query delle prenotazioni con gli addebiti e i partecipanti.
pub(crate) fn bookings_sql() -> String {
    BOOKINGS
        .replace("CHARGES_OF", crate::booking_shares::CHARGES_OF)
        .replace("PAID", crate::booking_shares::PAID)
}

/// Lo spazio prenotato: nome, persone ammesse, entità, modulo e chi prenota.
#[derive(sqlx::FromRow)]
pub(crate) struct Space {
    pub name: String,
    pub party_min: Option<i32>,
    pub party_max: Option<i32>,
    pub entity: Uuid,
    pub form: sqlx::types::Json<ParticipationForm>,
    /// `public`, `registered` o `members`.
    pub access: String,
    pub condition: Option<Value>,
}

/// Dal portale prenota chi lo spazio ammette: i soci dell'ente se è per i soci, e chi soddisfa
/// la condizione.
async fn admitted(
    conn: &mut PgConnection,
    space: Uuid,
    s: &Space,
    person: Uuid,
) -> Result<(), AppError> {
    if s.access == "members" && !crate::space_rates::is_member(&mut *conn, space, person).await? {
        return Err(AppError::SpaceNotAllowed("solo soci".into()));
    }
    if let Some(cond) = &s.condition {
        let today = crate::tenancy::today(&mut *conn).await?;
        let facts = conditions::person_facts(&mut *conn, person, today).await?;
        if !conditions::evaluate(cond, &facts) {
            return Err(AppError::SpaceNotAllowed("condizione dello spazio".into()));
        }
    }
    Ok(())
}

/// Chi prenota per chi: la segreteria (`payment.record`) per chiunque, gli altri per sé e per i
/// minori di cui sono tutori.
pub(crate) async fn may_book(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    person: Uuid,
) -> Result<(), AppError> {
    if person == current.person_id || has(conn, current.id, PAYMENT_RECORD).await? {
        return Ok(());
    }
    crate::portal::visible(conn, current.person_id, person)
        .await
        .map(|_| ())
}

/// Prenota un orario: libero, nelle fasce di apertura, entro l'anticipo e con le persone
/// ammesse. Resta trattenuto per pagare (gratis = confermato subito). Basta l'accesso.
#[utoipa::path(post, path = "/bookings", tag = "bookings", request_body = BookingInput, security(("session" = [])),
    responses((status = 201, body = Booking), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`space.busy`: qualcuno l'ha preso prima")))]
pub async fn book(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: axum::http::HeaderMap,
    Json(b): Json<BookingInput>,
) -> Result<(StatusCode, Json<Booking>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    may_book(&mut tx, &current, b.person_id).await?;
    let locale = &current.tenant.default_locale;
    let sp = space_of(&mut tx, b.space_id, locale).await?;
    let office = has(&mut tx, current.id, PAYMENT_RECORD).await?;
    if !office {
        admitted(&mut tx, b.space_id, &sp, b.person_id).await?;
    }
    let family: Vec<Uuid> = crate::portal::family(&mut tx, current.person_id)
        .await?
        .into_iter()
        .map(|p| p.id)
        .collect();
    let others = crate::booking_shares::resolve(
        &mut tx,
        sp.entity,
        b.person_id,
        office,
        &family,
        &b.participants,
    )
    .await?;
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    let via = Via {
        account: Some(current.id),
        office,
        origin: &origin,
    };
    let booking = crate::booking_flow::create(&mut tx, &sp, &b, &others, &via).await?;
    let made = sqlx::query_as(&format!("{} where b.id = $2", bookings_sql()))
        .bind(locale)
        .bind(booking)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(made)))
}

/// Lo spazio prenotabile e attivo.
pub(crate) async fn space_of(
    conn: &mut PgConnection,
    space: Uuid,
    locale: &str,
) -> Result<Space, AppError> {
    sqlx::query_as(
        "select coalesce(s.name_i18n ->> $2, s.name_i18n ->> 'it') as name, s.party_min, s.party_max,
                u.legal_entity_id as entity, s.booking_form as form, s.booking_access as access,
                s.booking_condition as condition
         from space s join section u on u.tenant_id = s.tenant_id and u.id = s.section_id
         where s.id = $1 and s.booking_status in ('published', 'hidden') and s.active",
    )
    .bind(space)
    .bind(locale)
    .fetch_optional(conn)
    .await?
    .ok_or(AppError::NotFound)
}

/// I turni di fila da `starts_at`: tutti nelle fasce di apertura e ognuno attaccato al precedente.
pub(crate) fn run_of(slots: &[DaySlot], starts_at: DateTime<Utc>, n: usize) -> Option<&[DaySlot]> {
    let i = slots.iter().position(|s| s.1 == starts_at)?;
    run_at(slots, i, n)
}

fn run_at(slots: &[DaySlot], i: usize, n: usize) -> Option<&[DaySlot]> {
    let run = slots.get(i..i + n)?;
    run.windows(2).all(|w| w[0].2 == w[1].1).then_some(run)
}

/// Prezzo di turni di fila e tariffa applicata (quella del primo): turno per turno, o una volta
/// sola con la durata intera se le regole dicono `once`.
pub(crate) fn run_price<'a>(
    run: &[DaySlot],
    rates: &'a [Rate],
    rules: &BookingRules,
    party: i32,
    member: bool,
) -> (Option<&'a Rate>, i64) {
    let priced = |local: NaiveDateTime, minutes: i64| {
        let facts = crate::space_rates::facts(local, minutes, party, member);
        let rate = rate_for(rates, local, &facts);
        (rate, crate::space_rates::price(rate, party, &facts))
    };
    let whole = (run[run.len() - 1].2 - run[0].1).num_minutes();
    if rules.run_pricing == "once" {
        return priced(run[0].0, whole);
    }
    let first = priced(run[0].0, minutes_of(&run[0]));
    let rest: i64 = run[1..].iter().map(|s| priced(s.0, minutes_of(s)).1).sum();
    let sum = first.1 + rest;
    match (rules.run_pricing.as_str(), rules.run_formula.as_deref()) {
        ("formula", Some(formula)) => {
            let mut facts = crate::space_rates::facts(run[0].0, whole, party, member);
            facts.insert("booking.slots".into(), json!(run.len()));
            let price = crate::price_rules::eval_formula(formula, sum, &facts).max(0);
            (first.0, price)
        }
        _ => (first.0, sum),
    }
}

/// I campi che la formula di più turni può usare: quelli delle tariffe e `booking.slots`.
fn run_catalog() -> Vec<conditions::CatalogField> {
    let mut catalog = crate::space_rates::catalog();
    catalog.push(conditions::CatalogField {
        field: "booking.slots".into(),
        kind: conditions::Kind::Number,
        param: None,
        label: None,
    });
    catalog
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CancelInput {
    pub reason: String,
}

/// Annulla una prenotazione: chi l'ha fatta fino alle ore della regola prima dell'inizio, la
/// segreteria sempre.
#[utoipa::path(post, path = "/bookings/{id}/cancel", tag = "bookings", params(("id" = Uuid, Path)),
    request_body = CancelInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn cancel(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(booking): Path<Uuid>,
    Json(c): Json<CancelInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let (space, person, starts_at): (Uuid, Uuid, DateTime<Utc>) = sqlx::query_as(
        "select space_id, person_id, starts_at from booking where id = $1 for update",
    )
    .bind(booking)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    may_book(&mut tx, &current, person).await?;
    if !has(&mut tx, current.id, PAYMENT_RECORD).await? {
        let rules = rules_of(&mut tx, space).await?;
        if starts_at - Duration::hours(rules.cancel_hours) < Utc::now() {
            return Err(invalid(format!(
                "si annulla fino a {} ore prima",
                rules.cancel_hours
            )));
        }
    }
    let reason = Some(c.reason.trim())
        .filter(|r| !r.is_empty())
        .unwrap_or("Annullata");
    crate::booking_flow::close(&mut tx, booking, reason, "cancelled").await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// La segreteria conferma una prenotazione in attesa, o dà il posto a chi è in lista d'attesa
/// (se l'orario è libero: resta da pagare). Permesso `payment.record`.
#[utoipa::path(post, path = "/bookings/{id}/confirm", tag = "bookings", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`space.busy`: l'orario non è libero")))]
pub async fn confirm(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(booking): Path<Uuid>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let status: String = sqlx::query_scalar("select status from booking where id = $1")
        .bind(booking)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    if status == "waitlist" {
        crate::booking_flow::promote(&mut tx, booking, true, Some(current.id)).await?;
    } else {
        crate::booking_flow::approve(&mut tx, booking).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// La segreteria rifiuta una prenotazione: libera lo spazio e annulla l'addebito, chi ha
/// prenotato riceve il motivo. Permesso `payment.record`.
#[utoipa::path(post, path = "/bookings/{id}/reject", tag = "bookings", params(("id" = Uuid, Path)),
    request_body = CancelInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn reject(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(booking): Path<Uuid>,
    Json(c): Json<CancelInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let reason = Some(c.reason.trim())
        .filter(|r| !r.is_empty())
        .unwrap_or("Rifiutata");
    crate::booking_flow::close(&mut tx, booking, reason, "rejected").await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct BookingChange {
    /// Nuovo inizio, con `slots` turni di fila; assente lascia l'orario com'è.
    pub starts_at: Option<DateTime<Utc>>,
    pub slots: Option<i32>,
    pub party_size: i32,
    #[serde(default)]
    #[schema(value_type = Object)]
    pub answers: Answers,
    #[serde(default)]
    pub attendees: Vec<Attendee>,
    /// I tag della prenotazione; assente = restano quelli che ha.
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

/// La segreteria corregge orario, persone e dati di una prenotazione aperta; il prezzo non
/// cambia. Permesso `payment.record`.
#[utoipa::path(put, path = "/bookings/{id}", tag = "bookings", params(("id" = Uuid, Path)),
    request_body = BookingChange, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`space.busy`: il nuovo orario è preso")))]
pub async fn change(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(booking): Path<Uuid>,
    Json(c): Json<BookingChange>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let change = crate::booking_flow::Change {
        starts_at: c.starts_at,
        slots: c.slots,
        party_size: c.party_size,
        answers: &c.answers,
        attendees: &c.attendees,
    };
    crate::booking_flow::change(&mut tx, booking, &change).await?;
    if let Some(tags) = &c.tags {
        sqlx::query("update booking set tags = $2 where id = $1")
            .bind(booking)
            .bind(clean_tags(tags))
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct StatusInput {
    /// `confirmed`, `pending`, `no_show`, `cancelled` o `rejected`.
    pub status: String,
    /// Il motivo, per chi annulla o rifiuta.
    #[serde(default)]
    pub reason: String,
}

/// La segreteria cambia lo stato di una prenotazione. Permesso `payment.record`.
#[utoipa::path(post, path = "/bookings/{id}/status", tag = "bookings", params(("id" = Uuid, Path)),
    request_body = StatusInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`space.busy`: l'orario non è libero")))]
pub async fn set_status(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(booking): Path<Uuid>,
    Json(s): Json<StatusInput>,
) -> Result<StatusCode, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    crate::booking_flow::set_status(&mut tx, booking, &s.status, &s.reason, current.id).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct ListQuery {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    pub space_id: Option<Uuid>,
    /// Solo di questa persona (e la segreteria vede tutti).
    pub person_id: Option<Uuid>,
    /// Anche le annullate e le rifiutate.
    #[serde(default)]
    pub closed: bool,
    /// Solo degli spazi di questa tipologia.
    pub kind: Option<String>,
    /// Solo con questo tag, della prenotazione o dello spazio.
    pub tag: Option<String>,
}

/// Prenotazioni di un periodo: la segreteria tutte, gli altri le proprie e dei figli.
#[utoipa::path(get, path = "/bookings", tag = "bookings", params(ListQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Booking>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<ListQuery>,
) -> Result<Json<Vec<Booking>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let office = has(&mut tx, current.id, PAYMENT_RECORD).await?;
    if !office {
        let person = q.person_id.ok_or(AppError::Forbidden(PAYMENT_RECORD))?;
        may_book(&mut tx, &current, person).await?;
    }
    let rows = sqlx::query_as(&format!(
        "{} where b.starts_at < $3 and b.ends_at > $2 and ($4::uuid is null or b.space_id = $4)
                      and ($5::uuid is null or b.person_id = $5) and ($6 or b.status not in ('cancelled', 'rejected'))
                      and ($7::text is null or s.kind = $7)
                      and ($8::text is null or $8 = any(b.tags) or $8 = any(s.tags))
         order by b.starts_at",
        bookings_sql()
    ))
    .bind(&current.tenant.default_locale)
    .bind(q.from)
    .bind(q.to)
    .bind(q.space_id)
    .bind(q.person_id)
    .bind(q.closed)
    .bind(&q.kind)
    .bind(q.tag.as_deref().map(|t| t.trim().to_lowercase()))
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct BookingsExport {
    pub from: DateTime<Utc>,
    pub to: DateTime<Utc>,
    /// `csv` (predefinito), `xlsx` o `pdf`.
    #[param(inline)]
    pub format: Option<crate::tabular::FileFormat>,
}

/// La tabella delle prenotazioni di uno spazio nel periodo, senza permessi né transazione.
pub(crate) async fn bookings_table(
    conn: &mut PgConnection,
    locale: &str,
    space_id: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<crate::tabular::Table, AppError> {
    use crate::tabular::{Cell, Table};
    let (name, form): (String, sqlx::types::Json<ParticipationForm>) = sqlx::query_as(
        "select coalesce(name_i18n ->> $2, name_i18n ->> 'it'), booking_form from space where id = $1",
    )
    .bind(space_id)
    .bind(locale)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(AppError::NotFound)?;
    let rows: Vec<Booking> = sqlx::query_as(&format!(
        "{} where b.space_id = $4 and b.starts_at < $3 and b.ends_at > $2 and b.status not in ('cancelled', 'rejected')
         order by b.starts_at",
        bookings_sql()
    ))
    .bind(locale)
    .bind(from)
    .bind(to)
    .bind(space_id)
    .fetch_all(&mut *conn)
    .await?;
    let rome = |t: DateTime<Utc>| t.with_timezone(&chrono_tz::Europe::Rome);
    let mut headers: Vec<String> = [
        "Data",
        "Inizio",
        "Fine",
        "Chi prenota",
        "Persone",
        "Tariffe",
        "Stato",
        "Importo",
    ]
    .map(String::from)
    .to_vec();
    headers.extend(form.headers("order"));
    if form.attendees {
        headers.push("Partecipante".into());
        headers.extend(form.headers("attendee"));
    }
    let mut out = vec![];
    for b in &rows {
        let mut base = vec![
            Cell::Date(rome(b.starts_at).date_naive()),
            Cell::Text(rome(b.starts_at).format("%H:%M").to_string()),
            Cell::Text(rome(b.ends_at).format("%H:%M").to_string()),
            Cell::Text(b.person_name.clone()),
            Cell::Text(b.party_size.to_string()),
            Cell::Text(
                b.tickets
                    .iter()
                    .map(|t| format!("{} × {}", t.quantity, t.label))
                    .collect::<Vec<_>>()
                    .join(", "),
            ),
            Cell::Text(b.status.clone()),
            Cell::Money(b.amount_cents),
        ];
        base.extend(form.cells("order", &b.answers));
        if form.attendees && !b.attendees.is_empty() {
            for a in &b.attendees {
                let mut row = base.clone();
                row.push(Cell::Text(a.name()));
                row.extend(form.cells("attendee", &Value::Object(a.answers.clone())));
                out.push(row);
            }
        } else {
            out.push(base);
        }
    }
    Ok(Table {
        name: format!("prenotazioni-{}", crate::forms::file_slug(&name)),
        headers,
        rows: out,
        archival: false,
    })
}

/// Le prenotazioni di uno spazio in un periodo come file, con le risposte al modulo: una riga per
/// partecipante se lo spazio li chiede. Permesso `payment.record`.
#[utoipa::path(get, path = "/spaces/{id}/bookings/export", tag = "bookings", params(("id" = Uuid, Path), BookingsExport),
    security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream"), (status = 404, body = ErrorBody)))]
pub async fn export(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(space): Path<Uuid>,
    Query(q): Query<BookingsExport>,
) -> Result<axum::response::Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let table =
        bookings_table(&mut tx, &current.tenant.default_locale, space, q.from, q.to).await?;
    let name: String = sqlx::query_scalar(
        "select coalesce(name_i18n ->> $2, name_i18n ->> 'it') from space where id = $1",
    )
    .bind(space)
    .bind(&current.tenant.default_locale)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    table
        .download(
            q.format.unwrap_or(crate::tabular::FileFormat::Csv),
            state.pdf_service.as_deref(),
            &format!("Prenotazioni · {name}"),
        )
        .await
}

/// Le trattenute scadute senza un pagamento in corso decadono e liberano lo spazio (worker).
pub async fn expire_holds(pool: &PgPool) -> Result<u64, AppError> {
    let tenants: Vec<Uuid> =
        sqlx::query_scalar("select id from platform.tenant where status = 'active'")
            .fetch_all(pool)
            .await?;
    let mut expired = 0;
    for tenant in tenants {
        let one = async {
            let mut tx = crate::tenancy::begin(pool, tenant).await?;
            let due: Vec<Uuid> = sqlx::query_scalar(
                &"select b.id from booking b
                 where b.status = 'held' and b.hold_expires_at < now()
                   and not exists (select 1 from payment_allocation pa
                                   join payment y on y.tenant_id = pa.tenant_id and y.id = pa.payment_id
                                   join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
                                   where i.charge_id in CHARGES_OF and y.status = 'pending'
                                     -- la pagina di pagamento dura al massimo 30 minuti oltre la trattenuta
                                     and y.created_at > now() - interval '35 minutes')
                 for update of b skip locked"
                    .replace("CHARGES_OF", crate::booking_shares::CHARGES_OF),
            )
            .fetch_all(&mut *tx)
            .await?;
            for booking in due {
                crate::booking_flow::close(&mut tx, booking, "Tempo per pagare scaduto", "cancelled")
                    .await?;
                expired += 1;
            }
            tx.commit().await?;
            Ok::<_, AppError>(())
        }
        .await;
        crate::tenancy::logged(tenant, "prenotazioni trattenute scadute", one);
    }
    Ok(expired)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fasce_di_apertura() {
        assert!(hours_ok(&json!({"mo": [["16:00", "22:00"]]})).is_ok());
        assert!(hours_ok(&json!({"xx": [["16:00", "22:00"]]})).is_err());
        assert!(hours_ok(&json!({"mo": [["22:00", "16:00"]]})).is_err());
    }
}

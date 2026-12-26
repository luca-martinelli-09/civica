//! Prenotazioni degli spazi (analisi M9, F7): orari liberi dalle fasce di apertura, tariffa della
//! fascia, prenotazione trattenuta durante il pagamento e confermata quando l'addebito è pagato.
//! Lo spazio si occupa subito in `space_occupation`: fra due richieste per lo stesso orario passa
//! una sola, perché decide il vincolo di esclusione del database. Le trattenute non pagate
//! decadono (worker) e liberano lo spazio.

use crate::sql::Fetch as _;
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, Utc};
use laravel::db::{self, col};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::error::AppError;
use crate::forms::{Answers, Attendee, ParticipationForm};
use crate::levels::{self, Level, Origin};
use crate::models;
use crate::space_rates::{Rate, rate_for, rates_of};
use crate::support::time::to_naive;

pub(crate) fn invalid(why: impl Into<String>) -> AppError {
    AppError::SpaceInvalid(why.into())
}

/// Regole di prenotazione: quelle dello spazio, o del padre, o le predefinite.
#[laravel::input]
#[derive(Serialize, Clone, utoipa::ToSchema)]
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
    /// Come si può pagare, fra i metodi dell'entità: `card` e `paypal` (trattenuta finché non si
    /// paga), `bank_transfer` e `cash` (l'addebito resta aperto); vuoto = tutti quelli
    /// dell'entità. Valgono ancora `online` e `on_site`.
    #[serde(default)]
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
    /// Firme dei tutori quando prenota per un minore dal portale: `one` (basta chi prenota),
    /// `one_with_declaration` (chi prenota dichiara che l'altro è d'accordo) o `both` (finché
    /// l'altro non firma la prenotazione resta in attesa della segreteria).
    #[serde(default = "one_guardian")]
    pub guardian_signature_rule: String,
}

fn one_guardian() -> String {
    "one".into()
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
        self.bookable(crate::support::time::now_utc(), starts_at, ends_at, office)
    }

    /// Come `bookable_at`, all'ora data.
    fn bookable(
        &self,
        now: DateTime<Utc>,
        starts_at: DateTime<Utc>,
        ends_at: DateTime<Utc>,
        office: bool,
    ) -> bool {
        let min = if office { 0 } else { self.min_advance_hours };
        let started = starts_at <= now && ends_at > now;
        // una giornata intera (23–25 ore col cambio d'ora) si prenota anche il giorno stesso
        let all_day = ends_at - starts_at >= Duration::hours(23);
        let soon = starts_at > now + Duration::hours(min) || ((self.running || all_day) && started);
        soon && starts_at <= now + Duration::days(self.advance_days)
    }
}

fn confirmed() -> String {
    "confirmed".into()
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

/// I tag ripuliti: minuscoli, senza spazi ai lati, senza vuoti né doppioni, i primi 50.
pub(crate) fn clean_tags(tags: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for t in tags.iter().take(50) {
        let t = t.trim().to_lowercase();
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

/// Regole dello spazio, o del padre, o predefinite.
pub(crate) async fn rules_of(space: Uuid) -> Result<BookingRules, AppError> {
    let (own, parent): (Option<Value>, Option<Value>) = db::table("space as s")
        .left_join(
            "space as p",
            col("p.tenant_id").eq(col("s.tenant_id")) & col("p.id").eq(col("s.parent_space_id")),
        )
        .select(["s.booking_rules", "p.booking_rules"])
        .filter(col("s.id").eq(space))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(merged_rules(own, parent))
}

fn merged_rules(own: Option<Value>, parent: Option<Value>) -> BookingRules {
    let at = |level| Origin {
        level,
        id: None,
        name: String::new(),
    };
    let value = levels::resolve([(at(Level::ParentSpace), parent), (at(Level::Space), own)]).value;
    let mut rules: BookingRules = serde_json::from_value(value).unwrap_or_default();
    rules.payment_methods =
        crate::actions::payment_methods::clean(&rules.payment_methods).unwrap_or_default();
    rules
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
    pub prices: Vec<crate::actions::price_lists::PriceChoice>,
    /// Il turno è tutto il giorno (una data senza orario).
    pub all_day: bool,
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
    space: Uuid,
    day: NaiveDate,
    step: i64,
) -> Result<Vec<DaySlot>, AppError> {
    let plan = crate::space_periods::day_plan(space, day, step).await?;
    slots_in(space, &[(day, plan)]).await
}

/// Gli orari di più giorni dalle loro fasce già lette, in ordine.
async fn slots_in(
    space: Uuid,
    plans: &[(NaiveDate, Vec<crate::space_periods::Band>)],
) -> Result<Vec<DaySlot>, AppError> {
    let (mut starts, mut minutes, mut caps) = (vec![], vec![], vec![]);
    for (day, plan) in plans {
        for band in plan {
            for at in band.starts(*day) {
                starts.push(at);
                minutes.push(band.minutes as i32);
                caps.push(band.capacity);
            }
        }
    }
    if starts.is_empty() {
        return Ok(vec![]);
    }
    // SQL: CTE ricorsiva sui sottospazi, turni da array (`unnest`), ora locale e intervalli `tsrange`
    Ok(crate::sql::query(
        "with recursive parts(id) as (select $1::uuid union select x.id from space x join parts on x.parent_space_id = parts.id),
              -- la durata si somma all'istante, non all'ora locale: nella notte del cambio d'ora
              -- un turno dura comunque i suoi minuti
              t as (select u.local_start, u.local_start at time zone 'Europe/Rome' as starts_at,
                           (u.local_start at time zone 'Europe/Rome') + make_interval(mins => u.mins) as ends_at, u.cap
                    from unnest($2::timestamp[], $3::int[], $4::int[]) as u(local_start, mins, cap))
         select t.local_start, t.starts_at, t.ends_at,
                not exists (select 1 from space_occupation o
                            where o.space_id in (select id from parts)
                              and tsrange(o.starts_at, o.ends_at) && tsrange(t.starts_at at time zone 'UTC', t.ends_at at time zone 'UTC')
                              and not (t.cap is not null and o.source = 'shared' and o.source_id = $1)),
                case when t.cap is not null then
                  t.cap - coalesce((select sum(b.party_size) from booking b
                                    where b.space_id = $1 and b.status in ('held', 'pending', 'confirmed')
                                      and tsrange(b.starts_at, b.ends_at) && tsrange(t.starts_at at time zone 'UTC', t.ends_at at time zone 'UTC')), 0)::int
                end
         from t
         -- le ore che a marzo non esistono (dalle 2 alle 3) non sono turni
         where (t.starts_at at time zone 'Europe/Rome') = t.local_start
         order by t.local_start",
    )
    .bind(space)
    .bind(&starts)
    .bind(&minutes)
    .bind(&caps).all()
    .await?)
}

/// Minuti di un turno.
pub(crate) fn minutes_of(slot: &DaySlot) -> i64 {
    (slot.2 - slot.1).num_minutes()
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DayQuery {
    #[param(value_type = NaiveDate)]
    pub day: laravel::time::civil::Date,
    /// Persone, per il prezzo (predefinito 1).
    #[param(nullable)]
    pub party: Option<i32>,
    /// Anche gli orari già passati come liberi: solo per la segreteria, che sposta una
    /// prenotazione per correggere i dati.
    #[param(nullable)]
    pub past: Option<bool>,
}

/// Gli orari di un giorno col prezzo per il numero di persone.
pub(crate) async fn slots_of(
    space: Uuid,
    q: &DayQuery,
    member: bool,
    public: bool,
    office: bool,
) -> Result<Vec<Slot>, AppError> {
    let rules = rules_of(space).await?;
    let rates = rates_of(space).await?;
    let party = q.party.unwrap_or(1).max(1);
    let (past, now) = (
        office && q.past == Some(true),
        crate::support::time::now_utc(),
    );
    let day = to_naive(q.day);
    let rows = day_slots(space, day, rules.slot_minutes).await?;
    let plan = crate::space_periods::day_plan(space, day, rules.slot_minutes).await?;
    // i tariffari dei turni, letti una volta
    let mut lists: std::collections::HashMap<String, Vec<crate::actions::price_lists::PriceItem>> =
        Default::default();
    for code in plan.iter().filter_map(|b| b.price_list.clone()) {
        if let std::collections::hash_map::Entry::Vacant(e) = lists.entry(code) {
            let items = crate::actions::price_lists::items_of(e.key()).await?;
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
                .map_while(|run| run_price(run, &rates, &rules, party, member).1)
                .collect()
        })
        .collect();
    // i posti presi per tariffa, solo nei turni con tariffe a posti contati
    let mut takens = vec![];
    for slot in &rows {
        let counted =
            list_at(slot.0).is_some_and(|items| items.iter().any(|i| i.capacity.is_some()));
        takens.push(if counted {
            crate::actions::price_lists::taken(space, slot.1, slot.2, None).await?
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
            let price = match items {
                Some(items) => items
                    .iter()
                    // al pubblico anche il minimo è solo fra le tariffe che vede
                    .filter(|i| !public || i.condition.is_none())
                    .map(|i| i.amount_cents)
                    .min()
                    .or(Some(0)),
                None => crate::space_rates::price(rate, party, &facts),
            };
            Slot {
                starts_at,
                ends_at,
                free: free
                    && price.is_some()
                    && ((past && starts_at <= now)
                        || rules.bookable_at(starts_at, ends_at, office))
                    && places_left.is_none_or(|l| l >= party),
                amount_cents: price.unwrap_or(0),
                pricing_mode: rate
                    .filter(|_| items.is_none())
                    .map(|r| r.pricing_mode.clone()),
                places_left,
                run_cents,
                prices: items
                    .map(|items| crate::actions::price_lists::choices(items, public, &taken))
                    .unwrap_or_default(),
                all_day: crate::space_periods::band_at(&plan, local).is_some_and(|b| b.all_day),
            }
        })
        .collect())
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct DaysQuery {
    /// Dal giorno (predefinito oggi).
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    /// Al giorno (predefinito fin dove si prenota).
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
}

/// Un giorno con orari che si prenotano adesso.
#[derive(Serialize, utoipa::ToSchema)]
pub struct SpaceDay {
    pub day: NaiveDate,
    /// Gli orari prenotabili del giorno, liberi o pieni.
    pub slots: i32,
    /// Quelli ancora liberi.
    pub free: i32,
    /// Spazio condiviso: i posti rimasti nell'orario più libero.
    pub places_left: Option<i32>,
    /// Un turno solo, di tutto il giorno (una data senza orario).
    pub all_day: bool,
}

/// I giorni fra `from` e `to` con almeno un orario che si prenota adesso, al più un anno dentro
/// l'anticipo massimo delle regole: per scegliere la data da un elenco o da un calendario.
pub(crate) async fn days_of(
    space: Uuid,
    q: &DaysQuery,
    office: bool,
) -> Result<Vec<SpaceDay>, AppError> {
    let rules = rules_of(space).await?;
    let today = crate::tenancy::today().await?;
    let from = q.from.map(to_naive).unwrap_or(today).max(today);
    let last = today + Duration::days(rules.advance_days.clamp(0, 366));
    let to = q.to.map(to_naive).unwrap_or(last).min(last);
    let schedule = crate::space_periods::Schedule::load(space, rules.slot_minutes).await?;
    let plans: Vec<_> = from
        .iter_days()
        .take_while(|d| *d <= to)
        .map(|day| (day, schedule.day(day)))
        .collect();
    let mut by_day: std::collections::HashMap<NaiveDate, Vec<DaySlot>> = Default::default();
    for slot in slots_in(space, &plans).await? {
        by_day.entry(slot.0.date()).or_default().push(slot);
    }
    let mut out = vec![];
    for (day, plan) in plans {
        let open: Vec<DaySlot> = by_day
            .remove(&day)
            .unwrap_or_default()
            .into_iter()
            .filter(|s| rules.bookable_at(s.1, s.2, office))
            .collect();
        if open.is_empty() {
            continue;
        }
        let free: Vec<&DaySlot> = open
            .iter()
            .filter(|s| s.3 && s.4.is_none_or(|l| l > 0))
            .collect();
        out.push(SpaceDay {
            day,
            slots: open.len() as i32,
            free: free.len() as i32,
            places_left: free
                .iter()
                .filter_map(|s| s.4)
                .max()
                .or(open[0].4.map(|_| 0)),
            all_day: plan.len() == 1 && plan[0].all_day,
        });
    }
    Ok(out)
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
    #[sqlx(json)]
    pub tags: Vec<String>,
    /// Turni di fila che si possono prendere.
    #[sqlx(default)]
    pub max_slots: i64,
    /// `card`, `paypal`, `bank_transfer`, `cash`: solo quelli attivi; vuoto = a pagamento non si
    /// prenota da qui.
    #[sqlx(default)]
    pub payment_methods: Vec<String>,
    /// Sugli orari pieni ci si mette in lista d'attesa.
    #[sqlx(default)]
    pub waitlist: bool,
    /// Le tariffe a scelta del tariffario dello spazio; vuoto = una tariffa automatica.
    #[sqlx(skip)]
    pub prices: Vec<crate::actions::price_lists::PriceChoice>,
    /// In primo piano nella home del portale.
    pub featured: bool,
}

/// Gli spazi prenotabili, coi turni di fila ammessi; `public` solo quelli aperti a tutti. I
/// nascosti compaiono solo per la segreteria (`all`) o chiesti per codice (`only`).
pub(crate) async fn bookable_spaces(
    locale: &str,
    public: bool,
    only: Option<&str>,
    all: bool,
) -> Result<Vec<BookableSpace>, AppError> {
    #[derive(sqlx::FromRow)]
    struct Row {
        #[sqlx(flatten)]
        space: BookableSpace,
        own_rules: Option<Value>,
        parent_rules: Option<Value>,
        entity: Uuid,
        has_list: bool,
    }
    // SQL: `tags` è un jsonb, che il query builder non legge in un `Vec`; con le regole del padre e
    // l'entità dell'unità, per non rileggerle spazio per spazio
    let rows: Vec<Row> = crate::sql::query(
        "select s.id, s.code, coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it') as name, s.party_min, s.party_max,
                s.booking_form as form, s.booking_access as access, s.shared_capacity, s.kind, s.description, s.location, s.tags, s.featured,
                s.booking_rules as own_rules, p.booking_rules as parent_rules, u.legal_entity_id as entity,
                s.price_list_id is not null as has_list
         from space s
         join section u on u.tenant_id = s.tenant_id and u.id = s.section_id
         left join space p on p.tenant_id = s.tenant_id and p.id = s.parent_space_id
         where s.active and (not $2 or s.booking_access = 'public') and ($3::text is null or s.code = $3)
           and (s.booking_status = 'published' or (s.booking_status = 'hidden' and ($3::text is not null or $4)))
         order by 2",
    )
    .bind(locale)
    .bind(public)
    .bind(only)
    .bind(all).all()
    .await?;
    let mut active: std::collections::HashMap<Uuid, Vec<String>> = Default::default();
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let rules = merged_rules(row.own_rules, row.parent_rules);
        if let std::collections::hash_map::Entry::Vacant(e) = active.entry(row.entity) {
            e.insert(crate::actions::payment_methods::active(row.entity).await?);
        }
        let mut r = row.space;
        r.max_slots = rules.max_slots;
        r.payment_methods = crate::actions::payment_methods::narrow(
            active[&row.entity].clone(),
            &rules.payment_methods,
        );
        r.waitlist = rules.waitlist;
        if row.has_list
            && let Some((_, items)) = crate::actions::price_lists::of_space(r.id).await?
        {
            r.prices = crate::actions::price_lists::choices(&items, public, &Default::default());
        }
        out.push(r);
    }
    Ok(out)
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BookingInput {
    pub space_id: Uuid,
    pub person_id: Uuid,
    #[schema(value_type = DateTime<Utc>)]
    pub starts_at: laravel::time::Timestamp,
    /// Le tariffe scelte, se lo spazio ha un tariffario: le persone sono la loro somma.
    #[serde(default)]
    pub tickets: Vec<crate::actions::price_lists::TicketLine>,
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
    /// Dal portale, per un minore della famiglia: i consensi obbligatori che non ha ancora.
    #[serde(default)]
    pub consents: Vec<crate::actions::booking_guardians::BookingConsent>,
    /// Dal portale, per un minore: chi prenota dichiara che l'altro tutore è d'accordo (regola
    /// `one_with_declaration` dello spazio o di un'informativa).
    #[serde(default)]
    pub declaration: bool,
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
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub starts_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub ends_at: DateTime<Utc>,
    pub party_size: i32,
    /// `held`, `confirmed`, `cancelled`, `no_show`.
    pub status: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub hold_expires_at: Option<DateTime<Utc>>,
    pub amount_cents: i64,
    /// La rata da pagare, per il pagamento online.
    pub installment_id: Option<Uuid>,
    /// L'addebito di chi prenota (anche annullato), per i pagamenti nella pagina della prenotazione.
    pub charge_id: Option<Uuid>,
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
    pub tickets: Vec<crate::actions::price_lists::TicketLine>,
    /// Quando è entrata col codice.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub checked_in_at: Option<DateTime<Utc>>,
    /// Il codice per l'ingresso e il link (le prenotazioni di prima non ce l'hanno).
    pub code: Option<String>,
    #[sqlx(json)]
    pub tags: Vec<String>,
    /// Tipologia e tag dello spazio, per filtrare.
    pub space_kind: String,
    #[sqlx(json)]
    pub space_tags: Vec<String>,
}

const BOOKINGS: &str = "select b.id, b.space_id, coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it') as space_name,
            b.person_id, concat_ws(' ', p.first_name, p.last_name) as person_name, b.starts_at, b.ends_at,
            b.party_size, b.status, b.hold_expires_at,
            coalesce((select sum(TOTAL) from charge c where c.id in CHARGES_OF), 0)::bigint as amount_cents,
            (select i.id from installment i where i.charge_id = b.charge_id and i.cancelled_at is null order by i.seq limit 1) as installment_id,
            b.charge_id,
            not exists (select 1 from charge c where c.id in CHARGES_OF and not PAID) as paid,
            coalesce((select sum(i.amount_cents - coalesce((select sum(pa.amount_cents) from payment_allocation pa
                        join payment y on y.tenant_id = pa.tenant_id and y.id = pa.payment_id
                        where pa.installment_id = i.id and y.status not in ('failed', 'cancelled')), 0))
                      from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
                      where i.charge_id = b.charge_id and i.cancelled_at is null and c.cancelled_at is null), 0)::bigint as due_cents,
            coalesce((select jsonb_agg(jsonb_build_object('person_id', x.id, 'name', concat_ws(' ', x.first_name, x.last_name),
                        'share_cents', TOTAL, 'paid', c.id is null or PAID) order by x.last_name)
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
        .replace("TOTAL", crate::booking_shares::TOTAL)
}

/// Lo spazio prenotato: nome, persone ammesse, entità, modulo e chi prenota.
#[derive(db::FromRow)]
pub(crate) struct Space {
    pub name: String,
    pub party_min: Option<i32>,
    pub party_max: Option<i32>,
    pub entity: Uuid,
    #[db(json)]
    pub form: ParticipationForm,
    /// `public`, `registered` o `members`.
    pub access: String,
    pub condition: Option<Value>,
}

/// Lo spazio prenotabile e attivo.
pub(crate) async fn space_of(space: Uuid, locale: &str) -> Result<Space, AppError> {
    db::table("space as s")
        .join(
            "section as u",
            col("u.tenant_id").eq(col("s.tenant_id")) & col("u.id").eq(col("s.section_id")),
        )
        .select([
            db::raw!("coalesce(s.name_i18n ->> {locale}, s.name_i18n ->> 'it')").alias("name"),
        ])
        .add_select(["s.party_min", "s.party_max", "u.legal_entity_id as entity"])
        .add_select(["s.booking_form as form", "s.booking_access as access"])
        .add_select(["s.booking_condition as condition"])
        .filter(col("s.id").eq(space) & col("s.booking_status").is_in(["published", "hidden"]))
        .filter(col("s.active").eq(true))
        .first()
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
/// sola con la durata intera se le regole dicono `once`. `None` se una formula non dà un risultato.
pub(crate) fn run_price<'a>(
    run: &[DaySlot],
    rates: &'a [Rate],
    rules: &BookingRules,
    party: i32,
    member: bool,
) -> (Option<&'a Rate>, Option<i64>) {
    let priced = |local: NaiveDateTime, minutes: i64| {
        let facts = crate::space_rates::facts(local, minutes, party, member);
        let rate = rate_for(rates, local, &facts);
        (rate, crate::space_rates::price(rate, party, &facts))
    };
    let whole = (run[run.len() - 1].2 - run[0].1).num_minutes();
    if rules.run_pricing == "once" {
        return priced(run[0].0, whole);
    }
    let first = priced(run[0].0, minutes_of(&run[0])).0;
    let sum: Option<i64> = run.iter().map(|s| priced(s.0, minutes_of(s)).1).sum();
    match (rules.run_pricing.as_str(), rules.run_formula.as_deref()) {
        ("formula", Some(formula)) => {
            let mut facts = crate::space_rates::facts(run[0].0, whole, party, member);
            facts.insert("booking.slots".into(), json!(run.len()));
            let price = sum
                .and_then(|sum| crate::actions::price_rules::eval_formula(formula, sum, &facts))
                .map(|p| p.max(0));
            (first, price)
        }
        _ => (first, sum),
    }
}

/// La tabella delle prenotazioni di uno spazio nel periodo, senza permessi né transazione.
pub(crate) async fn bookings_table(
    locale: &str,
    space_id: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<crate::tabular::Table, AppError> {
    use crate::tabular::{Cell, Table};
    let space = models::Space::find(space_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let name = space_name(&space, locale);
    let form: ParticipationForm = serde_json::from_value(space.booking_form)
        .map_err(|e| AppError::Internal(e.to_string()))?;
    // SQL: la query delle prenotazioni (addebiti, quote e partecipanti in jsonb)
    let rows: Vec<Booking> = crate::sql::query_built(&format!(
        "{} where b.space_id = $4 and b.starts_at < $3 and b.ends_at > $2 and b.status not in ('cancelled', 'rejected')
         order by b.starts_at",
        bookings_sql()
    ))
    .bind(locale)
    .bind(from)
    .bind(to)
    .bind(space_id).all()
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

/// Il nome dello spazio nella lingua, o in italiano (come `coalesce(name_i18n ->> lingua, … 'it')`).
pub(crate) fn space_name(space: &models::Space, locale: &str) -> String {
    let text = |key: &str| space.name_i18n.get(key).and_then(Value::as_str);
    text(locale)
        .or_else(|| text("it"))
        .unwrap_or_default()
        .to_owned()
}

/// Le trattenute scadute senza un pagamento in corso decadono e liberano lo spazio (worker).
pub async fn expire_holds() -> Result<u64, AppError> {
    let tenants: Vec<Uuid> = db::table("platform.tenant")
        .filter(col("status").eq("active"))
        .pluck("id")
        .await?;
    let mut expired = 0;
    for tenant in tenants {
        let one = crate::tenancy::run(tenant, async || {
            // SQL: `for update of b skip locked` su una condizione annidata sugli incassi in corso
            let due: Vec<Uuid> = crate::sql::query_built(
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
            ).scalar_all()
            .await?;
            for booking in due {
                crate::booking_flow::close(booking, "Tempo per pagare scaduto", "cancelled")
                    .await?;
                expired += 1;
            }
            Ok::<_, AppError>(())
        })
        .await;
        crate::tenancy::logged(tenant, "prenotazioni trattenute scadute", one);
    }
    Ok(expired)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_giornata_intera_si_prenota_il_giorno_stesso() {
        let rules = BookingRules::default();
        let now = Utc::now();
        let day = (now - Duration::hours(2), now + Duration::hours(22));
        let slot = (now - Duration::hours(1), now + Duration::hours(1));
        assert!(rules.bookable(now, day.0, day.1, false));
        assert!(!rules.bookable(now, slot.0, slot.1, false));
    }
}

//! Il percorso di una prenotazione: nasce trattenuta (si paga online), in attesa della segreteria,
//! confermata o in lista d'attesa; occupano lo spazio solo trattenuta, in attesa e confermata.
//! Rifiutata, annullata o scaduta lo libera, e chi è in lista d'attesa su quell'orario riceve
//! un'email. Ogni passaggio manda a chi ha prenotato un'email col link firmato per vederla,
//! pagarla, annullarla o prendere il posto liberato.

use crate::sql::Fetch as _;
use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, Utc};
use laravel::db::{self, col, values};
use laravel::model::{create, update};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::bookings::{
    BookingInput, Space, day_slots, invalid, rules_of, run_of, run_price,
};
use crate::actions::checks;
use crate::error::AppError;
use crate::messages::{NewEmail, enqueue_email};
use crate::models::{self, Booking, BookingParticipant};
use crate::space_rates::rates_of;
use crate::support::time::{from_utc, to_utc};

/// Persone al massimo in una prenotazione, se lo spazio non ne indica meno.
const PARTY_LIMIT: i32 = 500;

/// Gli stati che occupano lo spazio.
pub(crate) const ACTIVE: &str = "('held', 'pending', 'confirmed')";

/// Chi prenota: l'account (nessuno dalla pagina pubblica), se è la segreteria, e l'indirizzo da
/// cui arriva, per i link nelle email.
pub(crate) struct Via<'a> {
    pub account: Option<Uuid>,
    /// La famiglia di chi prenota: gli altri partecipanti non hanno accettato niente.
    pub family: &'a [Uuid],
    pub office: bool,
    pub origin: &'a str,
    /// Manca la firma di un altro tutore di un minore: la prenotazione aspetta la segreteria.
    pub awaiting_signature: bool,
}

/// Uso della firma dei link di una prenotazione.
pub(crate) const LINK: &str = "booking";

fn new_code() -> String {
    Uuid::new_v4().simple().to_string()[..12].to_uppercase()
}

/// L'ora locale dell'ente (quella in cui si leggono fasce e giorni).
fn rome(at: DateTime<Utc>) -> NaiveDateTime {
    at.with_timezone(&chrono_tz::Europe::Rome).naive_local()
}

/// Il giorno locale dell'ente di un istante.
pub(crate) fn day_of(at: DateTime<Utc>) -> NaiveDate {
    rome(at).date()
}

/// La prenotazione bloccata fino alla fine della transazione, o `not_found`.
pub(crate) async fn locked(booking: Uuid) -> Result<Booking, AppError> {
    Booking::query()
        .filter(Booking::id.eq(booking))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)
}

/// Gli addebiti della prenotazione: di chi prenota e le quote dei partecipanti.
async fn charges_of(b: &Booking) -> Result<Vec<Uuid>, AppError> {
    let shares: Vec<Option<Uuid>> = BookingParticipant::query()
        .filter(BookingParticipant::booking_id.eq(b.id))
        .filter(BookingParticipant::share_charge_id.is_not_null())
        .pluck(BookingParticipant::share_charge_id)
        .await?;
    Ok(b.charge_id
        .into_iter()
        .chain(shares.into_iter().flatten())
        .collect())
}

/// Crea la prenotazione: turni di fila nelle fasce di apertura, entro l'anticipo, con le persone
/// e i posti ammessi, prezzo secondo le regole. Lo stato viene da come si paga e dalle regole:
/// online e a pagamento resta trattenuta finché non si paga; sul posto, o gratis, è confermata o
/// in attesa della segreteria; in lista d'attesa non occupa niente e non addebita niente.
pub(crate) async fn create(
    sp: &Space,
    b: &BookingInput,
    others: &[Uuid],
    via: &Via<'_>,
) -> Result<Uuid, AppError> {
    let mut check_approval = false;
    for person in std::iter::once(&b.person_id).chain(others) {
        // il motivo di un blocco è di quella persona: lo legge solo la segreteria o la famiglia
        let findings = if via.office || via.family.contains(person) {
            checks::enforce(*person, "booking").await?
        } else {
            checks::enforce_anonymous(*person, "booking").await?
        };
        check_approval |= checks::needs_approval(&findings);
    }
    let rules = rules_of(b.space_id).await?;
    let asked = to_utc(b.starts_at);
    // col tariffario chi prenota sceglie le tariffe, e le persone sono la loro somma
    let local = rome(asked);
    let list = match crate::actions::price_lists::at(b.space_id, local, rules.slot_minutes).await? {
        Some((code, items)) => {
            let facts;
            let who = if via.office {
                crate::actions::price_lists::Who::Office
            } else if via.account.is_some() {
                let today = crate::tenancy::today().await?;
                facts = crate::actions::conditions::person_facts(b.person_id, today).await?;
                crate::actions::price_lists::Who::Person(&facts)
            } else {
                crate::actions::price_lists::Who::Anonymous
            };
            let lines =
                crate::actions::price_lists::priced(&items, &b.tickets, &who).map_err(invalid)?;
            if let Some(full) = lines.iter().find(|l| {
                items
                    .iter()
                    .any(|i| i.code == l.code && i.capacity.is_some_and(|c| l.quantity > c))
            }) {
                return Err(invalid(format!(
                    "non ci sono tanti posti per «{}»",
                    full.label
                )));
            }
            Some((code, lines))
        }
        None => None,
    };
    let chosen: Option<i32> = list
        .as_ref()
        .map(|(_, lines)| lines.iter().map(|l| l.quantity).sum());
    let party_size = chosen.unwrap_or(b.party_size).max(1 + others.len() as i32);
    // senza un massimo dello spazio vale comunque un tetto: ogni persona può diventare un biglietto
    if sp.party_min.is_some_and(|m| party_size < m)
        || party_size > sp.party_max.unwrap_or(PARTY_LIMIT)
    {
        return Err(invalid("numero di persone fuori dai limiti dello spazio"));
    }
    let n = b.slots.max(1);
    if i64::from(n) > rules.max_slots {
        return Err(invalid(format!(
            "al massimo {} turni di fila",
            rules.max_slots
        )));
    }
    let asked_method = b.payment_method.as_deref().unwrap_or("online");
    let method = crate::actions::payment_methods::of_booking(asked_method)
        .ok_or_else(|| invalid("metodo di pagamento"))?;
    let waitlist = b.waitlist;
    if waitlist && (!(rules.waitlist || via.office) || b.pass_id.is_some() || !others.is_empty()) {
        return Err(invalid("lista d'attesa"));
    }
    let (answers, attendees) = sp
        .form
        .fill(&b.answers, &b.attendees, party_size as usize)
        .map_err(invalid)?;
    let now = crate::support::time::now_utc();
    if let (Some(max), false) = (rules.max_per_person, via.office) {
        under_limit(b.space_id, b.person_id, max).await?;
    }
    let day = day_of(asked);
    let all = day_slots(b.space_id, day, rules.slot_minutes).await?;
    let run = run_of(&all, asked, n as usize)
        .ok_or_else(|| invalid("orari fuori dalle fasce di apertura o non di fila"))?;
    let (starts_at, ends_at) = (run[0].1, run[run.len() - 1].2);
    if !rules.bookable_at(starts_at, run[0].2, via.office) {
        return Err(invalid(window(&rules, via.office)));
    }
    let rates = rates_of(b.space_id).await?;
    // senza accesso la persona si ritrova da nome ed email, che chiunque può scrivere: il prezzo
    // da socio vale solo per chi è entrato o per la segreteria
    let member = (via.office || via.account.is_some())
        && crate::space_rates::is_member(b.space_id, b.person_id).await?;
    let (rate, full) = match &list {
        Some((_, lines)) => (None, list_price(run, lines, &rules, party_size, member)),
        None => run_price(run, &rates, &rules, party_size, member),
    };
    let full = full.ok_or_else(|| invalid(NO_PRICE))?;
    // col carnet o l'abbonamento non c'è niente da pagare
    let amount = if b.pass_id.is_some() { 0 } else { full };
    if amount > 0 && !via.office {
        let active =
            crate::actions::payment_methods::of_space(b.space_id, &rules.payment_methods).await?;
        // «online» e «on_site» dicono solo se si paga adesso: basta un metodo di quel tipo
        let ok = active.iter().any(|m| {
            m == asked_method
                || (["online", "on_site"].contains(&asked_method)
                    && crate::actions::payment_methods::of_booking(m) == Some(method))
        });
        if !ok {
            return Err(invalid("metodo di pagamento"));
        }
    }
    let split = b.split && !others.is_empty();
    // online la quota di chi non paga cade con la prenotazione; sul posto resterebbe un debito a
    // nome di chi non ha accettato niente
    if split
        && amount > 0
        && method != "online"
        && !via.office
        && others.iter().any(|p| !via.family.contains(p))
    {
        return Err(invalid(
            "le quote con chi non è della famiglia si dividono solo pagando online",
        ));
    }
    let needs_approval = (!via.office && (rules.default_status == "pending" || check_approval))
        || via.awaiting_signature;
    let status = if waitlist {
        "waitlist"
    } else if amount > 0 && method == "online" {
        "held"
    } else if needs_approval {
        "pending"
    } else {
        "confirmed"
    };
    let hold = (status == "held").then(|| {
        now + if split {
            Duration::hours(rules.split_hold_hours)
        } else {
            Duration::minutes(rules.hold_minutes)
        }
    });
    let applied = match (&list, rate) {
        (Some((code, lines)), _) => Some(
            json!({"price_list": code, "lines": lines, "party_size": party_size,
                                                "total_cents": amount, "split": split, "slots": n}),
        ),
        (None, Some(r)) => {
            let mut applied = crate::space_rates::applied(r, party_size, amount);
            applied["split"] = json!(split);
            applied["slots"] = json!(n);
            Some(applied)
        }
        (None, None) => None,
    };
    let units = pass_units(n, party_size, per_person(applied.as_ref()));
    let booking = create!(Booking {
        space_id: b.space_id,
        person_id: b.person_id,
        starts_at: from_utc(starts_at),
        ends_at: from_utc(ends_at),
        party_size,
        status,
        hold_expires_at: hold.map(from_utc),
        rate_applied: applied,
        created_by_account_id: via.account,
        answers: Value::Object(answers),
        attendees: serde_json::to_value(&attendees).expect("json"),
        code: new_code(),
        payment_method: (amount > 0).then_some(method),
        needs_approval,
        link_origin: Some(via.origin).filter(|o| !o.is_empty()),
    })
    .await?
    .id;
    if !waitlist {
        // qui si decide chi arriva primo
        place(booking).await?;
    }
    if let Some(pass) = b.pass_id {
        crate::actions::passes::spend(pass, b.person_id, b.space_id, day, booking, units).await?;
    }
    if !waitlist && amount > 0 {
        let quotas = if split {
            crate::booking_shares::shares(amount, 1 + others.len())
        } else {
            vec![amount]
        };
        let charge = bill(booking, b.person_id, quotas[0], via.account).await?;
        set_charge(booking, charge).await?;
        for (i, person) in others.iter().enumerate() {
            let share = match quotas.get(i + 1) {
                Some(q) if *q > 0 => Some(bill(booking, *person, *q, via.account).await?),
                _ => None,
            };
            create!(BookingParticipant {
                booking_id: booking,
                person_id: *person,
                share_charge_id: share,
            })
            .await?;
        }
    } else {
        for person in others {
            create!(BookingParticipant {
                booking_id: booking,
                person_id: *person,
            })
            .await?;
        }
    }
    passes(booking).await?;
    notify(booking, "booking").await?;
    Ok(booking)
}

/// I codici per persona, se lo spazio li dà: uno per ognuna, col nome del partecipante se il
/// modulo lo chiede. Cambiando le persone se ne aggiungono, o si tolgono gli ultimi non ancora
/// passati da un ingresso.
pub(crate) async fn passes(booking: Uuid) -> Result<(), AppError> {
    let b = Booking::find_or_fail(booking).await?;
    if !models::Space::find_or_fail(b.space_id)
        .await?
        .codes_per_person
    {
        return Ok(());
    }
    let party = b.party_size;
    let attendees: Vec<crate::forms::Attendee> =
        serde_json::from_value(b.attendees).map_err(|e| AppError::Internal(e.to_string()))?;
    let count = models::BookingPass::query()
        .filter(models::BookingPass::booking_id.eq(booking))
        .count()
        .await?;
    db::table("booking_pass")
        .filter(col("booking_id").eq(booking) & col("seq").gt(party))
        .filter(!db::exists(
            db::table("checkin as c").filter(col("c.booking_pass_id").eq(col("booking_pass.id"))),
        ))
        .delete()
        .await?;
    for seq in (count as i32 + 1)..=party {
        let holder = attendees
            .get(seq as usize - 1)
            .map(|a| a.name())
            .unwrap_or_else(|| format!("Persona {seq}"));
        // SQL: `on conflict do nothing` solo sul numero della persona: un codice ripetuto è un errore
        crate::sql::query(
            "insert into booking_pass (booking_id, seq, code, holder) values ($1, $2, $3, $4)
             on conflict (tenant_id, booking_id, seq) do nothing",
        )
        .bind(booking)
        .bind(seq as i16)
        .bind(new_code())
        .bind(holder)
        .exec()
        .await?;
    }
    Ok(())
}

/// Il messaggio dei limiti di tempo per prenotare.
pub(crate) fn window(rules: &crate::actions::bookings::BookingRules, office: bool) -> String {
    match (rules.min_advance_hours, office) {
        (h, false) if h > 0 => format!(
            "si prenota da {h} ore prima a {} giorni avanti",
            rules.advance_days
        ),
        _ => format!(
            "si prenota da adesso a {} giorni avanti",
            rules.advance_days
        ),
    }
}

/// Il prezzo delle tariffe scelte per i turni di fila: le tariffe sono a persona per turno, e
/// valgono le regole di più turni (somma, una volta sola, o la formula sulla somma).
fn list_price(
    run: &[crate::actions::bookings::DaySlot],
    lines: &[crate::actions::price_lists::TicketLine],
    rules: &crate::actions::bookings::BookingRules,
    party: i32,
    member: bool,
) -> Option<i64> {
    let per_slot: i64 = lines
        .iter()
        .map(|l| l.amount_cents * i64::from(l.quantity))
        .sum();
    let n = run.len() as i64;
    let whole = (run[run.len() - 1].2 - run[0].1).num_minutes();
    match (rules.run_pricing.as_str(), rules.run_formula.as_deref()) {
        ("once", _) => Some(per_slot),
        ("formula", Some(formula)) => {
            let mut facts = crate::space_rates::facts(run[0].0, whole, party, member);
            facts.insert("booking.slots".into(), json!(n));
            crate::actions::price_rules::eval_formula(formula, per_slot * n, &facts)
                .map(|p| p.max(0))
        }
        _ => Some(per_slot * n),
    }
}

/// La formula del prezzo non dà un risultato: meglio non prenotare che prenotare gratis.
const NO_PRICE: &str = "il prezzo non si può calcolare";

/// Cosa fare quando i posti dello spazio condiviso non bastano.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Room {
    /// Rifiuta: `space.busy`.
    Strict,
    /// La segreteria: `booking.over_capacity`, da confermare.
    Ask,
    /// La segreteria ha confermato: si va oltre la capienza.
    Force,
}

/// Occupa lo spazio per la prenotazione: tutto per sé, o nello spazio condiviso turno per turno
/// finché ci sono posti (contati uno alla volta sotto il lucchetto dello spazio).
async fn place(booking: Uuid) -> Result<(), AppError> {
    place_with(booking, Room::Strict).await
}

async fn place_with(booking: Uuid, room: Room) -> Result<(), AppError> {
    let b = Booking::find_or_fail(booking).await?;
    let (space, party) = (b.space_id, b.party_size);
    let (starts_at, ends_at) = (to_utc(b.starts_at), to_utc(b.ends_at));
    let Some(cap) = models::Space::find_or_fail(space).await?.shared_capacity else {
        return crate::actions::spaces::occupy(space, starts_at, ends_at, "booking", booking).await;
    };
    let rules = rules_of(space).await?;
    let day = day_of(starts_at);
    let slots = day_slots(space, day, rules.slot_minutes).await?;
    let plan = crate::space_periods::day_plan(space, day, rules.slot_minutes).await?;
    models::Space::query()
        .filter(models::Space::id.eq(space))
        .lock_for_update()
        .first()
        .await?;
    // turno per turno, coi posti della sua fascia; fuori dalle fasce (spostata dalla segreteria
    // su un orario d'altro tipo) valgono i posti dello spazio
    let mut from = starts_at;
    while from < ends_at {
        let slot = slots.iter().find(|s| s.1 <= from && from < s.2);
        let to = slot.map_or(ends_at, |s| s.2.min(ends_at));
        let places = slot
            .and_then(|s| crate::space_periods::band_at(&plan, s.0))
            .and_then(|b| b.capacity)
            .unwrap_or(cap);
        let (lower, upper) = (from_utc(from), from_utc(to));
        let taken: i64 = Booking::query()
            .filter(Booking::space_id.eq(space) & Booking::id.ne(booking))
            .filter(Booking::status.is_in(Booking::ACTIVE))
            .filter(db::raw!(
                "tsrange(starts_at, ends_at) && tsrange({lower}::timestamptz at time zone 'UTC', {upper}::timestamptz at time zone 'UTC')"
            ))
            .sum(Booking::party_size)
            .await?
            .unwrap_or(0);
        let over = taken + i64::from(party) > i64::from(places);
        match room {
            Room::Strict if over => return Err(AppError::SpaceBusy),
            Room::Ask if over => return Err(AppError::OverCapacity),
            _ => {}
        }
        if room != Room::Force {
            tariff_room(booking, space, from, to).await?;
        }
        crate::actions::spaces::share(space, from, to).await?;
        from = to;
    }
    Ok(())
}

/// Le tariffe a posti contati della prenotazione hanno ancora posto fra `from` e `to` (sotto il
/// lucchetto dello spazio).
async fn tariff_room(
    booking: Uuid,
    space: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<(), AppError> {
    // SQL: le righe delle tariffe scelte dal jsonb (`jsonb_array_elements`)
    let mine: Vec<(String, String, i64, i32)> = crate::sql::query(
        "select l ->> 'code', l ->> 'label', (l ->> 'quantity')::bigint, i.capacity
         from booking b, jsonb_array_elements(coalesce(b.rate_applied -> 'lines', '[]')) l,
              price_list p join price_list_item i on i.tenant_id = p.tenant_id and i.price_list_id = p.id
         where b.id = $1 and p.code = b.rate_applied ->> 'price_list' and i.code = l ->> 'code'
           and i.capacity is not null",
    )
    .bind(booking).all()
    .await?;
    if mine.is_empty() {
        return Ok(());
    }
    let taken = crate::actions::price_lists::taken(space, from, to, Some(booking)).await?;
    for (code, label, quantity, capacity) in mine {
        if taken.get(&code).copied().unwrap_or(0) + quantity > i64::from(capacity) {
            return Err(invalid(format!("non ci sono più posti per «{label}»")));
        }
    }
    Ok(())
}

/// L'addebito della prenotazione (o di una quota) a una persona, con la natura dell'entrata
/// della tariffa applicata.
async fn bill(
    booking: Uuid,
    person: Uuid,
    amount: i64,
    account: Option<Uuid>,
) -> Result<Uuid, AppError> {
    // SQL: nome dal jsonb i18n e natura dell'entrata dalla tariffa o dal tariffario scritti nel jsonb
    let (name, entity, section, local, nature, all_day): (
        String,
        Uuid,
        Uuid,
        NaiveDateTime,
        String,
        bool,
    ) = crate::sql::query(
            "select coalesce(s.name_i18n ->> 'it', s.code), u.legal_entity_id, u.id,
                    (b.starts_at at time zone 'UTC') at time zone 'Europe/Rome',
                    coalesce((select r.revenue_nature_code from space_rate r
                              where r.space_id = b.space_id and r.code = b.rate_applied ->> 'code' and r.retired_at is null),
                             (select l.revenue_nature_code from price_list l where l.code = b.rate_applied ->> 'price_list'),
                             'specific_consideration'),
                    b.ends_at - b.starts_at >= interval '23 hours'
             from booking b join space s on s.tenant_id = b.tenant_id and s.id = b.space_id
             join section u on u.tenant_id = s.tenant_id and u.id = s.section_id
             where b.id = $1",
        )
        .bind(booking).one()
        .await?;
    // una giornata intera è il giorno, non la mezzanotte
    let when = local.format(if all_day {
        "%d/%m/%Y"
    } else {
        "%d/%m/%Y %H:%M"
    });
    let description = format!("Prenotazione {name} {when}");
    crate::booking_shares::charge(
        "booking",
        entity,
        section,
        person,
        &description,
        local.date(),
        amount,
        &nature,
        account,
    )
    .await
}

/// La persona ha meno di `max` prenotazioni aperte nello spazio.
async fn under_limit(space: Uuid, person: Uuid, max: i64) -> Result<(), AppError> {
    // due richieste insieme della stessa persona contano una dopo l'altra
    models::Person::query()
        .filter(models::Person::id.eq(person))
        .lock_for_update()
        .first()
        .await?;
    let open = Booking::query()
        .filter(Booking::space_id.eq(space) & Booking::person_id.eq(person))
        .filter(Booking::status.is_in(Booking::ACTIVE))
        .filter(db::raw!("ends_at > now()"))
        .count()
        .await?;
    if open as i64 >= max {
        return Err(invalid(format!(
            "al massimo {max} prenotazioni aperte per persona"
        )));
    }
    Ok(())
}

/// Gli ingressi che una prenotazione toglie al titolo: uno a turno, per ogni persona dove si paga a
/// persona o a biglietto.
fn pass_units(slots: i32, party: i32, per_person: bool) -> i32 {
    slots * if per_person { party } else { 1 }
}

/// Lo dice la tariffa applicata.
fn per_person(applied: Option<&Value>) -> bool {
    applied.is_some_and(|r| r.get("price_list").is_some() || r["pricing_mode"] == "per_person")
}

/// Chi era in lista d'attesa prende il posto: lo spazio dev'essere libero. Dalla segreteria è
/// confermata e resta da pagare; da chi l'ha chiesto vale come una prenotazione nuova (online e
/// a pagamento resta trattenuta finché non paga).
pub(crate) async fn promote(
    booking: Uuid,
    office: bool,
    account: Option<Uuid>,
) -> Result<(), AppError> {
    let b = locked(booking).await?;
    if b.status != "waitlist" {
        return Err(invalid("non è in lista d'attesa"));
    }
    let rules = rules_of(b.space_id).await?;
    if !office {
        // chi conferma dal link ha i limiti di chi prenota adesso
        crate::actions::checks::enforce_anonymous(b.person_id, "booking").await?;
        if !rules.bookable_at(to_utc(b.starts_at), to_utc(b.ends_at), false) {
            return Err(invalid(window(&rules, false)));
        }
        if let Some(max) = rules.max_per_person {
            under_limit(b.space_id, b.person_id, max).await?;
        }
    }
    let amount = b.total_cents();
    let online = amount > 0 && b.payment_method.as_deref() == Some("online") && !office;
    let next = if online {
        "held"
    } else if b.needs_approval && !office {
        "pending"
    } else {
        "confirmed"
    };
    let minutes = rules.hold_minutes as i32;
    // la trattenuta parte dall'ora del database, come le altre
    let hold = if next == "held" {
        db::raw!("now() + make_interval(mins => {minutes}::int)")
    } else {
        db::raw!("null")
    };
    Booking::query()
        .filter(Booking::id.eq(booking))
        .update_values(values! { status: next, hold_expires_at: hold })
        .await?;
    place(booking).await?;
    if amount > 0 {
        let charge = bill(booking, b.person_id, amount, account).await?;
        set_charge(booking, charge).await?;
    }
    notify(booking, "booking").await
}

/// L'addebito di chi prenota.
async fn set_charge(booking: Uuid, charge: Uuid) -> Result<(), AppError> {
    update!(Booking::query().filter(Booking::id.eq(booking)) {
        charge_id: charge,
    })
    .await?;
    Ok(())
}

/// La segreteria conferma una prenotazione in attesa.
pub(crate) async fn approve(booking: Uuid) -> Result<(), AppError> {
    let done =
        update!(Booking::query().filter(Booking::id.eq(booking) & Booking::status.eq("pending")) {
            status: "confirmed",
        })
        .await?;
    if done == 0 {
        return Err(invalid("non è in attesa di conferma"));
    }
    notify(booking, "booking").await
}

/// Conferma (o mette in attesa della segreteria) le prenotazioni trattenute il cui addebito è
/// ormai pagato da questo incasso.
pub(crate) async fn confirm_paid(payment: Uuid) -> Result<(), AppError> {
    // SQL: `update … returning` su condizioni annidate sugli incassi delle quote
    let paid: Vec<Uuid> = crate::sql::query_built(&format!(
        "update booking b set status = case when b.needs_approval then 'pending' else 'confirmed' end,
                              hold_expires_at = null
         where b.status = 'held'
           and exists (select 1 from payment_allocation pa join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
                       where pa.payment_id = $1 and i.charge_id in {charges})
           and not exists (select 1 from charge c where c.id in {charges} and not {paid})
         returning b.id",
        charges = crate::booking_shares::CHARGES_OF,
        paid = crate::booking_shares::PAID
    ))
    .bind(payment).scalar_all()
    .await?;
    for booking in paid {
        notify(booking, "booking").await?;
    }
    Ok(())
}

/// Chiude una prenotazione (`cancelled` o `rejected`): libera lo spazio e annulla gli addebiti;
/// il già pagato torna libero sull'incasso, da rimborsare o mettere a credito. Chi era in lista
/// d'attesa su quell'orario riceve l'email del posto liberato.
pub(crate) async fn close(booking: Uuid, reason: &str, to: &str) -> Result<(), AppError> {
    // la riga resta bloccata fino alla fine: orario e spazio letti qui non cambiano
    let b = locked(booking).await?;
    let was = b.status.clone();
    let done = update!(Booking::query()
        .filter(Booking::id.eq(booking))
        .filter(Booking::status.is_in(["held", "pending", "confirmed", "waitlist", "no_show"])) {
        status: to,
        hold_expires_at: None,
        cancel_reason: reason,
    })
    .await?;
    if done == 0 {
        return Err(invalid("prenotazione già chiusa"));
    }
    let (space, starts_at, ends_at) = (b.space_id, to_utc(b.starts_at), to_utc(b.ends_at));
    crate::actions::spaces::release("booking", booking).await?;
    crate::actions::spaces::unshare(space, starts_at, ends_at).await?;
    // l'ingresso del carnet torna disponibile
    models::PassUse::query()
        .filter(models::PassUse::booking_id.eq(booking))
        .delete()
        .await?;
    for charge in charges_of(&b).await? {
        crate::actions::credit::cancel_charge(charge, "cancellation", reason).await?;
    }
    notify(booking, "booking").await?;
    if was != "waitlist" {
        place_freed(space, b.starts_at, b.ends_at).await?;
    }
    Ok(())
}

/// Chi è in lista d'attesa su un orario liberato riceve l'email del posto libero.
async fn place_freed(
    space: Uuid,
    lower: laravel::time::Timestamp,
    upper: laravel::time::Timestamp,
) -> Result<(), AppError> {
    let waiting = Booking::query()
        .filter(Booking::space_id.eq(space) & Booking::status.eq("waitlist"))
        .filter(db::raw!(
            "tsrange(starts_at, ends_at) && tsrange({lower}::timestamptz at time zone 'UTC', {upper}::timestamptz at time zone 'UTC')"
        ))
        .order_by(Booking::created_at)
        .pluck(Booking::id)
        .await?;
    for w in waiting {
        notify(w, "booking-place-free").await?;
    }
    Ok(())
}

/// Il link firmato per gestire la prenotazione.
pub(crate) fn manage_link(origin: &str, tenant: Uuid, code: &str) -> String {
    let signature = crate::crypto::sign_link(tenant, LINK, code);
    format!("{origin}/prenotazione/{code}?f={signature}")
}

fn euros(cents: i64) -> String {
    format!("{},{:02} €", cents / 100, cents % 100)
}

/// L'email a chi ha prenotato, col link firmato; senza email, codice o indirizzo d'origine non
/// parte niente (gli appuntamenti e le prenotazioni di prima non hanno codice).
pub(crate) async fn notify(booking: Uuid, template: &str) -> Result<(), AppError> {
    send(booking, template, json!({})).await
}

/// Come `notify`, con altri dati per il testo.
async fn send(booking: Uuid, template: &str, extra: Value) -> Result<(), AppError> {
    type Row = (
        Option<String>,
        Option<String>,
        String,
        Uuid,
        String,
        String,
        String,
        i64,
        Option<String>,
        Option<String>,
        String,
        String,
        Uuid,
    );
    // SQL: join con persona, spazio ed ente (`platform.tenant`), orari formattati nell'ora locale
    let row: Option<Row> = crate::sql::query(
        "select b.code, p.email, p.first_name, p.id, coalesce(s.name_i18n ->> t.default_locale, s.name_i18n ->> 'it'),
                to_char((b.starts_at at time zone 'UTC') at time zone 'Europe/Rome', 'DD/MM/YYYY HH24:MI') || '–'
                  || to_char((b.ends_at at time zone 'UTC') at time zone 'Europe/Rome', 'HH24:MI'),
                b.status, coalesce((b.rate_applied ->> 'total_cents')::bigint, 0), b.link_origin, b.cancel_reason,
                t.name, t.default_locale, t.id
         from booking b join person p on p.tenant_id = b.tenant_id and p.id = b.person_id
         join space s on s.tenant_id = b.tenant_id and s.id = b.space_id
         join platform.tenant t on t.id = b.tenant_id
         where b.id = $1",
    )
    .bind(booking).optional()
    .await?;
    let Some((
        Some(code),
        Some(email),
        name,
        person,
        space,
        when,
        status,
        amount,
        Some(origin),
        reason,
        tenant_name,
        locale,
        tenant,
    )) = row
    else {
        return Ok(());
    };
    let mut payload = json!({"name": name, "space": space, "when": when, "status": status,
                            "amount": euros(amount), "reason": reason.unwrap_or_default(),
                            "code": code, "tenant": tenant_name,
                            "secret_link": manage_link(&origin, tenant, &code)});
    if let (Some(payload), Value::Object(extra)) = (payload.as_object_mut(), extra) {
        payload.extend(extra);
    }
    enqueue_email(NewEmail {
        source: Some(("booking", booking)),
        person_id: Some(person),
        recipient: &email,
        template,
        locale: &locale,
        payload,
    })
    .await?;
    Ok(())
}

/// Cosa cambia la segreteria: l'orario (inizio e turni di fila), lo spazio, le persone e i dati
/// del modulo.
pub(crate) struct Change<'a> {
    pub starts_at: Option<DateTime<Utc>>,
    pub slots: Option<i32>,
    /// Un altro spazio; assente = lo stesso.
    pub space_id: Option<Uuid>,
    pub party_size: i32,
    pub answers: &'a crate::forms::Answers,
    pub attendees: &'a [crate::forms::Attendee],
    /// Spostata, lo si scrive per email a chi ha prenotato.
    pub notify: bool,
    /// Il nuovo prezzo (altro spazio o altri turni) è confermato: senza, `booking.price_change`.
    pub confirm_price: bool,
    /// Chi cambia, per le rettifiche dell'addebito; assente = dal link di chi ha prenotato, che
    /// non cambia né spazio né turni.
    pub account: Option<Uuid>,
}

/// La segreteria corregge una prenotazione aperta: nuovo orario nelle fasce di apertura, anche in
/// un altro spazio, persone, dati. Lo spazio si libera e si rioccupa coi controlli di una nuova
/// (orario preso, posti, tariffe a posti contati); chi era in lista d'attesa sul vecchio orario
/// riceve l'email del posto liberato, se l'orario liberato non è passato. Dal link di chi ha
/// prenotato si sposta solo prima dell'inizio e nella finestra di prenotazione; la segreteria
/// (`account`) sposta anche una prenotazione già iniziata o passata, e anche verso il passato, per
/// correggere i dati (verso il futuro resta il limite dei giorni d'anticipo). Il prezzo resta
/// quello pattuito se cambia solo l'orario; con un altro spazio o altri turni si ricalcola con
/// le tariffe (vedi `reprice`).
pub(crate) async fn change(booking: Uuid, c: &Change<'_>) -> Result<(), AppError> {
    let b = locked(booking).await?;
    let (was_space, status) = (b.space_id, b.status.clone());
    let (starts_at, ends_at) = (to_utc(b.starts_at), to_utc(b.ends_at));
    if !["held", "pending", "confirmed", "waitlist"].contains(&status.as_str()) {
        return Err(invalid("prenotazione chiusa"));
    }
    let space = c.space_id.unwrap_or(was_space);
    if space != was_space {
        // lo spazio nuovo dev'essere prenotabile, come per una prenotazione nuova
        crate::actions::bookings::space_of(space, "it").await?;
    }
    let sp = models::Space::find_or_fail(space).await?;
    let (party_min, party_max) = (sp.party_min, sp.party_max);
    let form: crate::forms::ParticipationForm =
        serde_json::from_value(sp.booking_form).map_err(|e| AppError::Internal(e.to_string()))?;
    let party = c.party_size.max(1);
    if party_min.is_some_and(|m| party < m) || party > party_max.unwrap_or(PARTY_LIMIT) {
        return Err(invalid("numero di persone fuori dai limiti dello spazio"));
    }
    let (answers, attendees) = form
        .fill(c.answers, c.attendees, party as usize)
        .map_err(invalid)?;
    let rules = rules_of(space).await?;
    let at = c.starts_at.or((space != was_space).then_some(starts_at));
    let all;
    let run = match at {
        Some(at) => {
            let n = c.slots.unwrap_or(1).max(1);
            if i64::from(n) > rules.max_slots {
                return Err(invalid(format!(
                    "al massimo {} turni di fila",
                    rules.max_slots
                )));
            }
            all = day_slots(space, day_of(at), rules.slot_minutes).await?;
            Some(
                run_of(&all, at, n as usize)
                    .ok_or_else(|| invalid("orari fuori dalle fasce di apertura o non di fila"))?,
            )
        }
        None => None,
    };
    let (from, to) = run.map_or((starts_at, ends_at), |r| (r[0].1, r[r.len() - 1].2));
    let moved = (from, to, space) != (starts_at, ends_at, was_space);
    let now = crate::support::time::now_utc();
    let office = c.account.is_some();
    if moved {
        if starts_at <= now && !office {
            return Err(invalid("la prenotazione è già iniziata: non si sposta"));
        }
        let first_end = run.map_or(to, |r| r[0].2);
        let past = office && from <= now;
        if !past && !rules.bookable_at(from, first_end, true) {
            return Err(invalid(window(&rules, true)));
        }
    }
    let before = if moved {
        place_and_time(booking).await?
    } else {
        None
    };
    // approvata per un orario: spostata dal link, torna alla segreteria
    let status = if moved && !office && b.needs_approval && status == "confirmed" {
        "pending".to_owned()
    } else {
        status
    };
    update!(Booking::query().filter(Booking::id.eq(booking)) {
        status: status.clone(),
        space_id: space,
        starts_at: from_utc(from),
        ends_at: from_utc(to),
        party_size: party,
        answers: Value::Object(answers),
        attendees: serde_json::to_value(&attendees).expect("json"),
    })
    .await?;
    passes(booking).await?;
    if status != "waitlist" {
        crate::actions::spaces::release("booking", booking).await?;
        crate::actions::spaces::unshare(was_space, starts_at, ends_at).await?;
        place(booking).await?;
    }
    // col carnet o l'abbonamento: il titolo deve valere anche dove e quando arriva
    let pass = if moved {
        let slots = run.map_or(slots_taken(&b), |r| r.len() as i64) as i32;
        let units = pass_units(slots, party, per_person(b.rate_applied.as_ref()));
        crate::actions::passes::respend(booking, b.person_id, space, day_of(from), units)
            .await
            .map_err(|e| match e {
                AppError::SpaceInvalid(why) => AppError::BookingPassInvalid(why),
                e => e,
            })?
    } else {
        None
    };
    // dal link si va a un altro orario solo se non costa di più: il prezzo lo cambia la segreteria
    if let (Some(run), None, false) = (run, &pass, office)
        && moved
        && price_today(&b, space, run, &rules, party).await? > b.total_cents()
    {
        return Err(invalid(
            "quell'orario costa di più: per spostarla scrivi alla segreteria",
        ));
    }
    if let Some(run) = run.filter(|r| space != was_space || r.len() as i64 != slots_taken(&b)) {
        reprice(&b, space, run, &rules, party, pass.as_ref(), c).await?;
    }
    if moved {
        // SQL: chiave di un jsonb. Il termine per annullare resta quello del primo orario se si
        // sposta dal link, o spostando si annullerebbe anche a termine scaduto; la segreteria lo azzera
        crate::sql::query(
            "update booking set rate_applied = case when $2 then rate_applied - 'first_start'
                 else jsonb_set(rate_applied, '{first_start}', to_jsonb($3::text)) end
             where id = $1 and rate_applied is not null",
        )
        .bind(booking)
        .bind(office)
        .bind(first_start(&b).to_rfc3339())
        .exec()
        .await?;
    }
    // un orario passato liberato non interessa a chi è in lista d'attesa
    if moved && status != "waitlist" && ends_at > now {
        place_freed(was_space, b.starts_at, b.ends_at).await?;
    }
    if let (true, Some((space, when))) = (moved && c.notify, before) {
        send(
            booking,
            "booking-moved",
            json!({"before_space": space, "before_when": when}),
        )
        .await?;
    }
    Ok(())
}

/// I turni della prenotazione com'erano al prezzo pattuito (le prenotazioni di prima: uno).
fn slots_taken(b: &Booking) -> i64 {
    b.rate_applied
        .as_ref()
        .and_then(|r| r.get("slots"))
        .and_then(Value::as_i64)
        .unwrap_or(1)
}

/// Divisa in quote.
fn is_split(b: &Booking) -> bool {
    b.rate_applied
        .as_ref()
        .and_then(|r| r.get("split"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Quanto costerebbe prenotarla oggi su questi turni: come `new_price`, ma con gli importi che il
/// tariffario ha in quell'orario invece di quelli pattuiti.
async fn price_today(
    b: &Booking,
    space: Uuid,
    run: &[crate::actions::bookings::DaySlot],
    rules: &crate::actions::bookings::BookingRules,
    party: i32,
) -> Result<i64, AppError> {
    let mut b = b.clone();
    let listed = b
        .rate_applied
        .as_mut()
        .filter(|r| r.get("price_list").is_some());
    if let Some(applied) = listed {
        let items = crate::actions::price_lists::at(space, run[0].0, rules.slot_minutes)
            .await?
            .map(|(_, items)| items)
            .unwrap_or_default();
        for line in applied["lines"].as_array_mut().into_iter().flatten() {
            let item = items
                .iter()
                .find(|i| line["code"] == i.code.as_str())
                .ok_or_else(|| invalid("a quell'orario non c'è la tariffa scelta"))?;
            line["amount_cents"] = json!(item.amount_cents);
        }
    }
    Ok(new_price(&b, space, run, rules, party).await?.1)
}

/// L'inizio da cui si conta il termine per annullare: il primo fra gli orari avuti dalla
/// prenotazione, se l'ha spostata chi ha prenotato.
pub fn first_start(b: &Booking) -> chrono::DateTime<chrono::Utc> {
    let now = crate::support::time::to_utc(b.starts_at);
    b.rate_applied
        .as_ref()
        .and_then(|r| r.get("first_start")?.as_str()?.parse().ok())
        .map_or(now, |first: chrono::DateTime<chrono::Utc>| first.min(now))
}

/// Quanto costa la prenotazione su questi turni, con la tariffa da applicare.
async fn new_price(
    b: &Booking,
    space: Uuid,
    run: &[crate::actions::bookings::DaySlot],
    rules: &crate::actions::bookings::BookingRules,
    party: i32,
) -> Result<(Option<Value>, i64), AppError> {
    let lines: Option<Vec<crate::actions::price_lists::TicketLine>> = b
        .rate_applied
        .as_ref()
        .filter(|r| r.get("price_list").is_some())
        .and_then(|r| serde_json::from_value(r["lines"].clone()).ok());
    let member = crate::space_rates::is_member(space, b.person_id).await?;
    if let Some(lines) = lines {
        let new = list_price(run, &lines, rules, party, member).ok_or_else(|| invalid(NO_PRICE))?;
        let mut applied = b.rate_applied.clone().expect("col tariffario");
        applied["total_cents"] = json!(new);
        return Ok((Some(applied), new));
    }
    let rates = rates_of(space).await?;
    let (rate, new) = run_price(run, &rates, rules, party, member);
    let new = new.ok_or_else(|| invalid(NO_PRICE))?;
    let applied = rate.map(|r| {
        let mut applied = crate::space_rates::applied(r, party, new);
        applied["split"] = json!(is_split(b));
        applied
    });
    Ok((applied, new))
}

/// Il prezzo della prenotazione spostata in un altro spazio o su altri turni, con le regole di una
/// nuova: col tariffario le tariffe scelte restano (al prezzo pattuito) e cambia solo il conto dei
/// turni; se no la tariffa automatica dello spazio. Col titolo (carnet, abbonamento) non si paga:
/// cambiano gli ingressi, già ricontati da `passes::respend`. Se cambia il prezzo, o gli ingressi
/// di un carnet, lo si conferma: `booking.price_change` col dettaglio in JSON (`before` e `after`
/// in centesimi, `shares` le quote divise col dovuto prima e dopo e se sono pagate, `pass` il
/// titolo con gli ingressi prima e dopo). Confermato, ogni addebito (di chi prenota e, divisa, di
/// ogni partecipante, ridivisa come prenotando) passa alla sua differenza con una rettifica
/// `modification` (gli sconti già fatti restano), anche se è già pagato: la differenza si incassa
/// o si rimborsa dalla pagina. La lista d'attesa non ha addebito: cambia solo il prezzo, che si
/// addebita prendendo il posto.
async fn reprice(
    b: &Booking,
    space: Uuid,
    run: &[crate::actions::bookings::DaySlot],
    rules: &crate::actions::bookings::BookingRules,
    party: i32,
    pass: Option<&crate::actions::passes::PassMove>,
    c: &Change<'_>,
) -> Result<(), AppError> {
    let old = b.total_cents();
    let split = is_split(b);
    let (applied, new) = match pass {
        // col titolo il prezzo resta zero
        Some(_) => (b.rate_applied.clone(), old),
        None => new_price(b, space, run, rules, party).await?,
    };
    let applied = applied.map(|mut a| {
        a["slots"] = json!(run.len());
        a
    });
    let units = pass.filter(|p| p.counted && p.before != p.after);
    if new == old && units.is_none() {
        // a prezzo invariato resta la tariffa pattuita, col conto dei turni giusto
        if let Some(mut same) = b.rate_applied.clone() {
            same["slots"] = json!(run.len());
            update!(Booking::query().filter(Booking::id.eq(b.id)) { rate_applied: same }).await?;
        }
        return Ok(());
    }
    let shares = if new == old {
        vec![]
    } else {
        charges_after(b, split, old, new).await?
    };
    if !c.confirm_price {
        // le quote si mostrano solo se divisa
        let quotas = if shares.len() > 1 { &shares[..] } else { &[] };
        return Err(AppError::BookingPriceChange(
            json!({"before": old, "after": new, "shares": quotas, "pass": units}).to_string(),
        ));
    }
    let account = c
        .account
        .ok_or_else(|| invalid("il prezzo lo cambia la segreteria"))?;
    update!(Booking::query().filter(Booking::id.eq(b.id)) { rate_applied: applied }).await?;
    if b.status == "waitlist" {
        return Ok(());
    }
    for s in shares.iter().filter(|s| s.after != s.before) {
        match (s.charge, s.participant) {
            (Some(charge), _) => {
                crate::actions::charges::change_total(
                    charge,
                    s.after,
                    "modification",
                    "Prenotazione spostata",
                    account,
                )
                .await?;
            }
            (None, None) => {
                let charge = bill(b.id, b.person_id, s.after, Some(account)).await?;
                update!(Booking::query().filter(Booking::id.eq(b.id)) {
                    charge_id: charge,
                    payment_method: Some(b.payment_method.clone().unwrap_or_else(|| "on_site".into())),
                })
                .await?;
            }
            (None, Some(participant)) => {
                // senza quota finora (prezzo sotto i centesimi delle persone): `booking_participant`
                // non si aggiorna (permessi), si rifà con la sua quota
                let charge = bill(b.id, s.person, s.after, Some(account)).await?;
                BookingParticipant::query()
                    .filter(BookingParticipant::id.eq(participant))
                    .delete()
                    .await?;
                create!(BookingParticipant {
                    booking_id: b.id,
                    person_id: s.person,
                    share_charge_id: Some(charge),
                })
                .await?;
            }
        }
    }
    Ok(())
}

/// Un addebito della prenotazione spostata: di chi prenota o, divisa, la quota di un partecipante.
#[derive(serde::Serialize)]
struct Share {
    #[serde(skip)]
    participant: Option<Uuid>,
    #[serde(skip)]
    person: Uuid,
    #[serde(skip)]
    charge: Option<Uuid>,
    name: String,
    /// Il dovuto ora (con sconti e rettifiche) e dopo, in centesimi.
    before: i64,
    after: i64,
    paid: bool,
}

/// Partecipante (assente = chi prenota), persona, nome, addebito, dovuto, pagato.
type ShareRow = (Option<Uuid>, Uuid, String, Option<Uuid>, i64, bool);

/// Gli addebiti dal prezzo `old` a `new`: chi prenota e, se la quota è divisa, i partecipanti, con
/// le quote di `booking_shares::shares` (il resto dei centesimi a chi prenota); ognuno cambia della
/// differenza fra la sua quota nuova e la vecchia.
async fn charges_after(
    b: &Booking,
    split: bool,
    old: i64,
    new: i64,
) -> Result<Vec<Share>, AppError> {
    // SQL: chi prenota per primo, poi i partecipanti (con la quota divisa), col dovuto di ogni
    // addebito con tutte le rettifiche (come `charges::change_total`) e se è pagato
    let rows: Vec<ShareRow> =
        crate::sql::query_built(&format!(
            "select x.participant, x.person_id, concat_ws(' ', p.first_name, p.last_name), c.id,
                    coalesce(c.list_amount_cents + coalesce((select sum(a.amount_cents) from charge_adjustment a
                                                             where a.charge_id = c.id), 0), 0)::bigint,
                    c.id is null or {paid}
             from (select null::uuid as participant, b.person_id, b.charge_id, 0 as ord, '' as sort_name
                   from booking b where b.id = $1
                   union all
                   select bp.id, bp.person_id, bp.share_charge_id, 1, x.last_name
                   from booking_participant bp join person x on x.tenant_id = bp.tenant_id and x.id = bp.person_id
                   where bp.booking_id = $1 and $2) x
             join person p on p.id = x.person_id
             left join charge c on c.id = x.charge_id
             order by x.ord, x.sort_name",
            paid = crate::booking_shares::PAID
        ))
        .bind(b.id)
        .bind(split)
        .all()
        .await?;
    let (was, now) = (
        crate::booking_shares::shares(old, rows.len()),
        crate::booking_shares::shares(new, rows.len()),
    );
    Ok(rows
        .into_iter()
        .zip(was.into_iter().zip(now))
        .map(
            |((participant, person, name, charge, due, paid), (was, now))| Share {
                participant,
                person,
                charge,
                name,
                before: due,
                after: (due + now - was).max(0),
                paid,
            },
        )
        .collect())
}

/// Lo spazio e l'orario della prenotazione, come nelle email.
async fn place_and_time(booking: Uuid) -> Result<Option<(String, String)>, AppError> {
    // SQL: nome dello spazio nella lingua dell'ente e orario nell'ora locale, come in `send`
    Ok(crate::sql::query(
        "select coalesce(s.name_i18n ->> t.default_locale, s.name_i18n ->> 'it'),
                to_char((b.starts_at at time zone 'UTC') at time zone 'Europe/Rome', 'DD/MM/YYYY HH24:MI') || '–'
                  || to_char((b.ends_at at time zone 'UTC') at time zone 'Europe/Rome', 'HH24:MI')
         from booking b join space s on s.tenant_id = b.tenant_id and s.id = b.space_id
         join platform.tenant t on t.id = b.tenant_id
         where b.id = $1",
    )
    .bind(booking)
    .optional()
    .await?)
}

/// Gli stati che tengono lo spazio occupato (`no_show` resta com'era: il turno è passato).
const PLACED: [&str; 4] = ["held", "pending", "confirmed", "no_show"];
/// Gli stati che la segreteria sceglie.
const STAFF: [&str; 6] = [
    "confirmed",
    "pending",
    "no_show",
    "waitlist",
    "cancelled",
    "rejected",
];

/// Riapre l'addebito di chi prenota annullato con la prenotazione: torna il dovuto tolto
/// dall'annullo (una rettifica `cancellation` al contrario e una rata con la scadenza dell'ultima),
/// con sconti e cambi d'importo di prima. Non lo riapre (`false`) se è annullato a mano o se il
/// denaro che lo pagava, liberato dall'annullo, è stato rimborsato o messo a credito: lì la
/// prenotazione riaperta ha un addebito nuovo. Le quote degli altri partecipanti e l'ingresso del
/// carnet non tornano.
async fn reactivate(charge: Uuid, account: Uuid) -> Result<bool, AppError> {
    // SQL: lucchetto sull'addebito; le ripartizioni tolte dall'annullo si leggono dall'audit
    // (`payment_allocation` non ricorda le righe cancellate), coi rimborsi dei loro incassi
    let row: Option<(bool, i64, NaiveDate, bool)> = crate::sql::query(
        "select c.cancelled_at is not null,
                -coalesce((select sum(a.amount_cents) from charge_adjustment a
                           where a.charge_id = c.id and a.kind = 'cancellation'), 0)::bigint,
                coalesce((select i.due_date from installment i where i.charge_id = c.id order by i.seq desc limit 1),
                         (now() at time zone 'Europe/Rome')::date),
                exists (select 1 from audit_log l
                        join installment i on i.id = (l.before ->> 'installment_id')::uuid and i.charge_id = c.id
                        join refund r on r.payment_id = (l.before ->> 'payment_id')::uuid
                        where l.entity = 'payment_allocation' and l.action = 'delete')
         from charge c where c.id = $1 for update",
    )
    .bind(charge)
    .optional()
    .await?;
    let Some((false, removed, due, false)) = row else {
        return Ok(false);
    };
    if removed > 0 {
        create!(models::ChargeAdjustment {
            charge_id: charge,
            kind: "cancellation",
            amount_cents: removed,
            reason: "Prenotazione riaperta",
            created_by_account_id: account,
        })
        .await?;
        create!(models::Installment {
            charge_id: charge,
            seq: crate::actions::transfers::next_seq(charge).await?,
            due_date: crate::support::time::from_naive(due),
            amount_cents: removed,
        })
        .await?;
    }
    Ok(true)
}

/// La segreteria porta la prenotazione in qualunque stato, anche riaprendo un'annullata. Chiudere
/// (annullata, rifiutata, in lista d'attesa) libera lo spazio e annulla gli addebiti; riaprire lo
/// occupa di nuovo e rifà l'addebito. Se i posti non bastano risponde `booking.over_capacity`,
/// a meno che `over` dica di andare oltre. Ogni passo resta nel registro (audit della tabella).
pub(crate) async fn set_status(
    booking: Uuid,
    to: &str,
    reason: &str,
    account: Uuid,
    over: bool,
) -> Result<(), AppError> {
    if !STAFF.contains(&to) {
        return Err(invalid("stato"));
    }
    let b = locked(booking).await?;
    let was = b.status.clone();
    if was == to {
        return Ok(());
    }
    let reason = Some(reason.trim()).filter(|r| !r.is_empty());
    let placed = PLACED.contains(&was.as_str());
    if ["cancelled", "rejected", "waitlist"].contains(&to) {
        if placed {
            let default = match to {
                "rejected" => "Rifiutata",
                "waitlist" => "In lista d'attesa",
                _ => "Annullata",
            };
            close(booking, reason.unwrap_or(default), to).await?;
        } else {
            update!(Booking::query().filter(Booking::id.eq(booking)) {
                status: to,
                hold_expires_at: None,
                cancel_reason: reason,
            })
            .await?;
            notify(booking, "booking").await?;
        }
        if to == "waitlist" {
            update!(Booking::query().filter(Booking::id.eq(booking)) { cancel_reason: None::<String> })
                .await?;
        }
        return Ok(());
    }
    // chi doveva pagare online e la segreteria tiene: non scade più, paga sul posto (la riga è
    // bloccata, lo stato letto è quello vero)
    let payment_method = if was == "held" {
        Some("on_site".to_owned())
    } else {
        b.payment_method.clone()
    };
    update!(Booking::query().filter(Booking::id.eq(booking)) {
        status: to,
        hold_expires_at: None,
        cancel_reason: None::<String>,
        payment_method,
    })
    .await?;
    if !placed {
        // riaperta (o dalla lista d'attesa): di nuovo nello spazio e da pagare
        place_with(booking, if over { Room::Force } else { Room::Ask }).await?;
        let amount = b.total_cents();
        let revived = match b.charge_id {
            Some(charge) => reactivate(charge, account).await?,
            None => false,
        };
        if amount > 0 && !revived {
            let charge = bill(booking, b.person_id, amount, Some(account)).await?;
            set_charge(booking, charge).await?;
        }
    }
    if to != "no_show" {
        notify(booking, "booking").await?;
    }
    Ok(())
}

//! Il percorso di una prenotazione: nasce trattenuta (si paga online), in attesa della segreteria,
//! confermata o in lista d'attesa; occupano lo spazio solo trattenuta, in attesa e confermata.
//! Rifiutata, annullata o scaduta lo libera, e chi è in lista d'attesa su quell'orario riceve
//! un'email. Ogni passaggio manda a chi ha prenotato un'email col link firmato per vederla,
//! pagarla, annullarla o prendere il posto liberato.

use chrono::{DateTime, Duration, NaiveDateTime, Utc};
use serde_json::{Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::bookings::{BookingInput, Space, day_slots, invalid, rules_of, run_of, run_price};
use crate::error::AppError;
use crate::messages::{NewEmail, enqueue_email};
use crate::space_rates::rates_of;

/// Persone al massimo in una prenotazione, se lo spazio non ne indica meno.
const PARTY_LIMIT: i32 = 500;

/// Gli stati che occupano lo spazio.
pub(crate) const ACTIVE: &str = "('held', 'pending', 'confirmed')";

/// Chi prenota: l'account (nessuno dalla pagina pubblica), se è la segreteria, e l'indirizzo da
/// cui arriva, per i link nelle email.
pub(crate) struct Via<'a> {
    pub account: Option<Uuid>,
    pub office: bool,
    pub origin: &'a str,
}

/// Uso della firma dei link di una prenotazione.
pub(crate) const LINK: &str = "booking";

fn new_code() -> String {
    Uuid::new_v4().simple().to_string()[..12].to_uppercase()
}

/// Crea la prenotazione: turni di fila nelle fasce di apertura, entro l'anticipo, con le persone
/// e i posti ammessi, prezzo secondo le regole. Lo stato viene da come si paga e dalle regole:
/// online e a pagamento resta trattenuta finché non si paga; sul posto, o gratis, è confermata o
/// in attesa della segreteria; in lista d'attesa non occupa niente e non addebita niente.
pub(crate) async fn create(
    tx: &mut PgConnection,
    sp: &Space,
    b: &BookingInput,
    others: &[Uuid],
    via: &Via<'_>,
) -> Result<Uuid, AppError> {
    let rules = rules_of(&mut *tx, b.space_id).await?;
    // col tariffario chi prenota sceglie le tariffe, e le persone sono la loro somma
    let local = sqlx::query_scalar("select $1 at time zone 'Europe/Rome'")
        .bind(b.starts_at)
        .fetch_one(&mut *tx)
        .await?;
    let list = match crate::price_lists::at(&mut *tx, b.space_id, local, rules.slot_minutes).await?
    {
        Some((code, items)) => {
            let facts;
            let who = if via.office {
                crate::price_lists::Who::Office
            } else if via.account.is_some() {
                let today = crate::tenancy::today(&mut *tx).await?;
                facts = crate::conditions::person_facts(&mut *tx, b.person_id, today).await?;
                crate::price_lists::Who::Person(&facts)
            } else {
                crate::price_lists::Who::Anonymous
            };
            let lines = crate::price_lists::priced(&items, &b.tickets, &who).map_err(invalid)?;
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
    let method = b.payment_method.as_deref().unwrap_or("online");
    let allowed = rules.payment_methods.iter().any(|m| m == method);
    if !["online", "on_site"].contains(&method) || !(allowed || via.office) {
        return Err(invalid("metodo di pagamento"));
    }
    let waitlist = b.waitlist;
    if waitlist && (!(rules.waitlist || via.office) || b.pass_id.is_some() || !others.is_empty()) {
        return Err(invalid("lista d'attesa"));
    }
    let (answers, attendees) = sp
        .form
        .fill(&b.answers, &b.attendees, party_size as usize)
        .map_err(invalid)?;
    let now = Utc::now();
    if let (Some(max), false) = (rules.max_per_person, via.office) {
        // due richieste insieme della stessa persona contano una dopo l'altra
        sqlx::query("select 1 from person where id = $1 for update")
            .bind(b.person_id)
            .execute(&mut *tx)
            .await?;
        let open: i64 = sqlx::query_scalar(&format!(
            "select count(*) from booking where space_id = $1 and person_id = $2
               and status in {ACTIVE} and ends_at > now()"
        ))
        .bind(b.space_id)
        .bind(b.person_id)
        .fetch_one(&mut *tx)
        .await?;
        if open >= max {
            return Err(invalid(format!(
                "al massimo {max} prenotazioni aperte per persona"
            )));
        }
    }
    let day = sqlx::query_scalar("select ($1 at time zone 'Europe/Rome')::date")
        .bind(b.starts_at)
        .fetch_one(&mut *tx)
        .await?;
    let all = day_slots(&mut *tx, b.space_id, day, rules.slot_minutes).await?;
    let run = run_of(&all, b.starts_at, n as usize)
        .ok_or_else(|| invalid("orari fuori dalle fasce di apertura o non di fila"))?;
    let (starts_at, ends_at) = (run[0].1, run[run.len() - 1].2);
    if !rules.bookable_at(starts_at, run[0].2, via.office) {
        return Err(invalid(window(&rules, via.office)));
    }
    let rates = rates_of(&mut *tx, b.space_id).await?;
    // senza accesso la persona si ritrova da nome ed email, che chiunque può scrivere: il prezzo
    // da socio vale solo per chi è entrato o per la segreteria
    let member = (via.office || via.account.is_some())
        && crate::space_rates::is_member(&mut *tx, b.space_id, b.person_id).await?;
    let (rate, full) = match &list {
        Some((_, lines)) => (None, list_price(run, lines, &rules, party_size, member)),
        None => run_price(run, &rates, &rules, party_size, member),
    };
    // col carnet o l'abbonamento non c'è niente da pagare
    let amount = if b.pass_id.is_some() { 0 } else { full };
    let split = b.split && !others.is_empty();
    let needs_approval = !via.office && rules.default_status == "pending";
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
    let booking: Uuid = sqlx::query_scalar(
        "insert into booking (space_id, person_id, starts_at, ends_at, party_size, status, hold_expires_at,
                              rate_applied, created_by_account_id, answers, attendees, code, payment_method,
                              needs_approval, link_origin)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15) returning id",
    )
    .bind(b.space_id)
    .bind(b.person_id)
    .bind(starts_at)
    .bind(ends_at)
    .bind(party_size)
    .bind(status)
    .bind(hold)
    .bind(applied)
    .bind(via.account)
    .bind(Value::Object(answers))
    .bind(sqlx::types::Json(&attendees))
    .bind(new_code())
    .bind((amount > 0).then_some(method))
    .bind(needs_approval)
    .bind(Some(via.origin).filter(|o| !o.is_empty()))
    .fetch_one(&mut *tx)
    .await?;
    if !waitlist {
        // qui si decide chi arriva primo
        place(&mut *tx, booking).await?;
    }
    if let Some(pass) = b.pass_id {
        crate::passes::spend(&mut *tx, pass, b.person_id, b.space_id, day, booking, n).await?;
    }
    if !waitlist && amount > 0 {
        let quotas = if split {
            crate::booking_shares::shares(amount, 1 + others.len())
        } else {
            vec![amount]
        };
        let charge = bill(&mut *tx, booking, b.person_id, quotas[0], via.account).await?;
        sqlx::query("update booking set charge_id = $2 where id = $1")
            .bind(booking)
            .bind(charge)
            .execute(&mut *tx)
            .await?;
        for (i, person) in others.iter().enumerate() {
            let share = match quotas.get(i + 1) {
                Some(q) if *q > 0 => Some(bill(&mut *tx, booking, *person, *q, via.account).await?),
                _ => None,
            };
            sqlx::query("insert into booking_participant (booking_id, person_id, share_charge_id) values ($1, $2, $3)")
                .bind(booking)
                .bind(person)
                .bind(share)
                .execute(&mut *tx)
                .await?;
        }
    } else {
        for person in others {
            sqlx::query("insert into booking_participant (booking_id, person_id) values ($1, $2)")
                .bind(booking)
                .bind(person)
                .execute(&mut *tx)
                .await?;
        }
    }
    passes(&mut *tx, booking).await?;
    notify(&mut *tx, booking, "booking").await?;
    Ok(booking)
}

/// I codici per persona, se lo spazio li dà: uno per ognuna, col nome del partecipante se il
/// modulo lo chiede. Cambiando le persone se ne aggiungono, o si tolgono gli ultimi non ancora
/// passati da un ingresso.
pub(crate) async fn passes(tx: &mut PgConnection, booking: Uuid) -> Result<(), AppError> {
    let (wanted, party, attendees, count): (bool, i32, sqlx::types::Json<Vec<crate::forms::Attendee>>, i64) =
        sqlx::query_as(
            "select s.codes_per_person, b.party_size, b.attendees,
                    (select count(*) from booking_pass p where p.booking_id = b.id)
             from booking b join space s on s.tenant_id = b.tenant_id and s.id = b.space_id where b.id = $1",
        )
        .bind(booking)
        .fetch_one(&mut *tx)
        .await?;
    if !wanted {
        return Ok(());
    }
    sqlx::query(
        "delete from booking_pass p where p.booking_id = $1 and p.seq > $2
           and not exists (select 1 from checkin c where c.booking_pass_id = p.id)",
    )
    .bind(booking)
    .bind(party)
    .execute(&mut *tx)
    .await?;
    for seq in (count as i32 + 1)..=party {
        let holder = attendees
            .0
            .get(seq as usize - 1)
            .map(|a| a.name())
            .unwrap_or_else(|| format!("Persona {seq}"));
        sqlx::query(
            "insert into booking_pass (booking_id, seq, code, holder) values ($1, $2, $3, $4)
             on conflict (tenant_id, booking_id, seq) do nothing",
        )
        .bind(booking)
        .bind(seq as i16)
        .bind(new_code())
        .bind(holder)
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

/// Il messaggio dei limiti di tempo per prenotare.
pub(crate) fn window(rules: &crate::bookings::BookingRules, office: bool) -> String {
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
    run: &[crate::bookings::DaySlot],
    lines: &[crate::price_lists::TicketLine],
    rules: &crate::bookings::BookingRules,
    party: i32,
    member: bool,
) -> i64 {
    let per_slot: i64 = lines
        .iter()
        .map(|l| l.amount_cents * i64::from(l.quantity))
        .sum();
    let n = run.len() as i64;
    let whole = (run[run.len() - 1].2 - run[0].1).num_minutes();
    match (rules.run_pricing.as_str(), rules.run_formula.as_deref()) {
        ("once", _) => per_slot,
        ("formula", Some(formula)) => {
            let mut facts = crate::space_rates::facts(run[0].0, whole, party, member);
            facts.insert("booking.slots".into(), json!(n));
            crate::price_rules::eval_formula(formula, per_slot * n, &facts).max(0)
        }
        _ => per_slot * n,
    }
}

/// Occupa lo spazio per la prenotazione: tutto per sé, o nello spazio condiviso turno per turno
/// finché ci sono posti (contati uno alla volta sotto il lucchetto dello spazio).
async fn place(tx: &mut PgConnection, booking: Uuid) -> Result<(), AppError> {
    let (space, starts_at, ends_at, party, cap): (
        Uuid,
        DateTime<Utc>,
        DateTime<Utc>,
        i32,
        Option<i32>,
    ) = sqlx::query_as(
        "select b.space_id, b.starts_at, b.ends_at, b.party_size, s.shared_capacity
         from booking b join space s on s.tenant_id = b.tenant_id and s.id = b.space_id where b.id = $1",
    )
    .bind(booking)
    .fetch_one(&mut *tx)
    .await?;
    let Some(cap) = cap else {
        return crate::spaces::occupy(&mut *tx, space, starts_at, ends_at, "booking", booking)
            .await;
    };
    let rules = rules_of(&mut *tx, space).await?;
    let day = sqlx::query_scalar("select ($1 at time zone 'Europe/Rome')::date")
        .bind(starts_at)
        .fetch_one(&mut *tx)
        .await?;
    let slots = day_slots(&mut *tx, space, day, rules.slot_minutes).await?;
    let plan = crate::space_periods::day_plan(&mut *tx, space, day, rules.slot_minutes).await?;
    sqlx::query("select 1 from space where id = $1 for update")
        .bind(space)
        .execute(&mut *tx)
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
        let taken: i64 = sqlx::query_scalar(&format!(
            "select coalesce(sum(party_size), 0) from booking
             where space_id = $1 and id <> $4 and status in {ACTIVE} and tstzrange(starts_at, ends_at) && tstzrange($2, $3)"
        ))
        .bind(space)
        .bind(from)
        .bind(to)
        .bind(booking)
        .fetch_one(&mut *tx)
        .await?;
        if taken + i64::from(party) > i64::from(places) {
            return Err(AppError::SpaceBusy);
        }
        tariff_room(&mut *tx, booking, space, from, to).await?;
        crate::spaces::share(&mut *tx, space, from, to).await?;
        from = to;
    }
    Ok(())
}

/// Le tariffe a posti contati della prenotazione hanno ancora posto fra `from` e `to` (sotto il
/// lucchetto dello spazio).
async fn tariff_room(
    tx: &mut PgConnection,
    booking: Uuid,
    space: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
) -> Result<(), AppError> {
    let mine: Vec<(String, String, i64, i32)> = sqlx::query_as(
        "select l ->> 'code', l ->> 'label', (l ->> 'quantity')::bigint, i.capacity
         from booking b, jsonb_array_elements(coalesce(b.rate_applied -> 'lines', '[]')) l,
              price_list p join price_list_item i on i.tenant_id = p.tenant_id and i.price_list_id = p.id
         where b.id = $1 and p.code = b.rate_applied ->> 'price_list' and i.code = l ->> 'code'
           and i.capacity is not null",
    )
    .bind(booking)
    .fetch_all(&mut *tx)
    .await?;
    if mine.is_empty() {
        return Ok(());
    }
    let taken = crate::price_lists::taken(&mut *tx, space, from, to, Some(booking)).await?;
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
    tx: &mut PgConnection,
    booking: Uuid,
    person: Uuid,
    amount: i64,
    account: Option<Uuid>,
) -> Result<Uuid, AppError> {
    let (name, entity, section, local, nature): (String, Uuid, Uuid, NaiveDateTime, String) =
        sqlx::query_as(
            "select coalesce(s.name_i18n ->> 'it', s.code), u.legal_entity_id, u.id,
                    b.starts_at at time zone 'Europe/Rome',
                    coalesce((select r.revenue_nature_code from space_rate r
                              where r.space_id = b.space_id and r.code = b.rate_applied ->> 'code' and r.retired_at is null),
                             (select l.revenue_nature_code from price_list l where l.code = b.rate_applied ->> 'price_list'),
                             'specific_consideration')
             from booking b join space s on s.tenant_id = b.tenant_id and s.id = b.space_id
             join section u on u.tenant_id = s.tenant_id and u.id = s.section_id
             where b.id = $1",
        )
        .bind(booking)
        .fetch_one(&mut *tx)
        .await?;
    let description = format!("Prenotazione {name} {}", local.format("%d/%m/%Y %H:%M"));
    crate::booking_shares::charge(
        &mut *tx,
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

/// Chi era in lista d'attesa prende il posto: lo spazio dev'essere libero. Dalla segreteria è
/// confermata e resta da pagare; da chi l'ha chiesto vale come una prenotazione nuova (online e
/// a pagamento resta trattenuta finché non paga).
pub(crate) async fn promote(
    tx: &mut PgConnection,
    booking: Uuid,
    office: bool,
    account: Option<Uuid>,
) -> Result<(), AppError> {
    let (status, person, space, amount, method, needs_approval): (
        String,
        Uuid,
        Uuid,
        i64,
        Option<String>,
        bool,
    ) = sqlx::query_as(
        "select status, person_id, space_id, coalesce((rate_applied ->> 'total_cents')::bigint, 0),
                payment_method, needs_approval
         from booking where id = $1 for update",
    )
    .bind(booking)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    if status != "waitlist" {
        return Err(invalid("non è in lista d'attesa"));
    }
    let online = amount > 0 && method.as_deref() == Some("online") && !office;
    let next = if online {
        "held"
    } else if needs_approval && !office {
        "pending"
    } else {
        "confirmed"
    };
    let hold_minutes = rules_of(&mut *tx, space).await?.hold_minutes;
    sqlx::query(
        "update booking set status = $2, hold_expires_at = case when $2 = 'held' then now() + make_interval(mins => $3::int) end
         where id = $1",
    )
    .bind(booking)
    .bind(next)
    .bind(hold_minutes as i32)
    .execute(&mut *tx)
    .await?;
    place(&mut *tx, booking).await?;
    if amount > 0 {
        let charge = bill(&mut *tx, booking, person, amount, account).await?;
        sqlx::query("update booking set charge_id = $2 where id = $1")
            .bind(booking)
            .bind(charge)
            .execute(&mut *tx)
            .await?;
    }
    notify(&mut *tx, booking, "booking").await
}

/// La segreteria conferma una prenotazione in attesa.
pub(crate) async fn approve(tx: &mut PgConnection, booking: Uuid) -> Result<(), AppError> {
    let done =
        sqlx::query("update booking set status = 'confirmed' where id = $1 and status = 'pending'")
            .bind(booking)
            .execute(&mut *tx)
            .await?;
    if done.rows_affected() == 0 {
        return Err(invalid("non è in attesa di conferma"));
    }
    notify(&mut *tx, booking, "booking").await
}

/// Conferma (o mette in attesa della segreteria) le prenotazioni trattenute il cui addebito è
/// ormai pagato da questo incasso.
pub(crate) async fn confirm_paid(conn: &mut PgConnection, payment: Uuid) -> Result<(), AppError> {
    let paid: Vec<Uuid> = sqlx::query_scalar(&format!(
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
    .bind(payment)
    .fetch_all(&mut *conn)
    .await?;
    for booking in paid {
        notify(&mut *conn, booking, "booking").await?;
    }
    Ok(())
}

/// Chiude una prenotazione (`cancelled` o `rejected`): libera lo spazio e annulla gli addebiti;
/// il già pagato torna libero sull'incasso, da rimborsare o mettere a credito. Chi era in lista
/// d'attesa su quell'orario riceve l'email del posto liberato.
pub(crate) async fn close(
    conn: &mut PgConnection,
    booking: Uuid,
    reason: &str,
    to: &str,
) -> Result<(), AppError> {
    let was: String = sqlx::query_scalar("select status from booking where id = $1 for update")
        .bind(booking)
        .fetch_optional(&mut *conn)
        .await?
        .ok_or(AppError::NotFound)?;
    let (space, starts_at, ends_at): (Uuid, DateTime<Utc>, DateTime<Utc>) = sqlx::query_as(
        "update booking set status = $3, hold_expires_at = null, cancel_reason = $2
         where id = $1 and status in ('held', 'pending', 'confirmed', 'waitlist')
         returning space_id, starts_at, ends_at",
    )
    .bind(booking)
    .bind(reason)
    .bind(to)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| invalid("prenotazione già chiusa"))?;
    crate::spaces::release(&mut *conn, "booking", booking).await?;
    crate::spaces::unshare(&mut *conn, space, starts_at, ends_at).await?;
    // l'ingresso del carnet torna disponibile
    sqlx::query("delete from pass_use where booking_id = $1")
        .bind(booking)
        .execute(&mut *conn)
        .await?;
    let charges: Vec<Uuid> = sqlx::query_scalar(&format!(
        "select c from booking b, lateral {} as c(c) where b.id = $1 and c is not null",
        crate::booking_shares::CHARGES_OF
    ))
    .bind(booking)
    .fetch_all(&mut *conn)
    .await?;
    for charge in charges {
        crate::credit::cancel_charge(&mut *conn, charge, "cancellation", reason).await?;
    }
    notify(&mut *conn, booking, "booking").await?;
    if was != "waitlist" {
        let waiting: Vec<Uuid> = sqlx::query_scalar(
            "select id from booking
             where space_id = $1 and status = 'waitlist' and tstzrange(starts_at, ends_at) && tstzrange($2, $3)
             order by created_at",
        )
        .bind(space)
        .bind(starts_at)
        .bind(ends_at)
        .fetch_all(&mut *conn)
        .await?;
        for w in waiting {
            notify(&mut *conn, w, "booking-place-free").await?;
        }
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
pub(crate) async fn notify(
    conn: &mut PgConnection,
    booking: Uuid,
    template: &str,
) -> Result<(), AppError> {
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
    let row: Option<Row> = sqlx::query_as(
        "select b.code, p.email, p.first_name, p.id, coalesce(s.name_i18n ->> t.default_locale, s.name_i18n ->> 'it'),
                to_char(b.starts_at at time zone 'Europe/Rome', 'DD/MM/YYYY HH24:MI') || '–'
                  || to_char(b.ends_at at time zone 'Europe/Rome', 'HH24:MI'),
                b.status, coalesce((b.rate_applied ->> 'total_cents')::bigint, 0), b.link_origin, b.cancel_reason,
                t.name, t.default_locale, t.id
         from booking b join person p on p.tenant_id = b.tenant_id and p.id = b.person_id
         join space s on s.tenant_id = b.tenant_id and s.id = b.space_id
         join platform.tenant t on t.id = b.tenant_id
         where b.id = $1",
    )
    .bind(booking)
    .fetch_optional(&mut *conn)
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
    enqueue_email(
        conn,
        NewEmail {
            person_id: Some(person),
            recipient: &email,
            template,
            locale: &locale,
            payload: json!({"name": name, "space": space, "when": when, "status": status,
                            "amount": euros(amount), "reason": reason.unwrap_or_default(),
                            "code": code, "tenant": tenant_name,
                            "secret_link": manage_link(&origin, tenant, &code)}),
        },
    )
    .await?;
    Ok(())
}

/// Cosa cambia la segreteria: l'orario (inizio e turni di fila), le persone e i dati del modulo.
pub(crate) struct Change<'a> {
    pub starts_at: Option<DateTime<Utc>>,
    pub slots: Option<i32>,
    pub party_size: i32,
    pub answers: &'a crate::forms::Answers,
    pub attendees: &'a [crate::forms::Attendee],
}

/// La segreteria corregge una prenotazione aperta: nuovo orario nelle fasce di apertura, persone,
/// dati. Lo spazio si libera e si rioccupa (se il nuovo orario è preso non cambia niente); il
/// prezzo resta quello pattuito, perché gli addebiti possono essere già pagati.
pub(crate) async fn change(
    tx: &mut PgConnection,
    booking: Uuid,
    c: &Change<'_>,
) -> Result<(), AppError> {
    let (space, status, starts_at, ends_at): (Uuid, String, DateTime<Utc>, DateTime<Utc>) =
        sqlx::query_as(
            "select space_id, status, starts_at, ends_at from booking where id = $1 for update",
        )
        .bind(booking)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    if !["held", "pending", "confirmed", "waitlist"].contains(&status.as_str()) {
        return Err(invalid("prenotazione chiusa"));
    }
    let (form, party_min, party_max): (
        sqlx::types::Json<crate::forms::ParticipationForm>,
        Option<i32>,
        Option<i32>,
    ) = sqlx::query_as("select booking_form, party_min, party_max from space where id = $1")
        .bind(space)
        .fetch_one(&mut *tx)
        .await?;
    let party = c.party_size.max(1);
    if party_min.is_some_and(|m| party < m) || party_max.is_some_and(|m| party > m) {
        return Err(invalid("numero di persone fuori dai limiti dello spazio"));
    }
    let (answers, attendees) = form
        .fill(c.answers, c.attendees, party as usize)
        .map_err(invalid)?;
    let (from, to) = match c.starts_at {
        Some(at) => {
            let rules = rules_of(&mut *tx, space).await?;
            let day = sqlx::query_scalar("select ($1 at time zone 'Europe/Rome')::date")
                .bind(at)
                .fetch_one(&mut *tx)
                .await?;
            let all = day_slots(&mut *tx, space, day, rules.slot_minutes).await?;
            let run = run_of(&all, at, c.slots.unwrap_or(1).max(1) as usize)
                .ok_or_else(|| invalid("orari fuori dalle fasce di apertura o non di fila"))?;
            (run[0].1, run[run.len() - 1].2)
        }
        None => (starts_at, ends_at),
    };
    sqlx::query(
        "update booking set starts_at = $2, ends_at = $3, party_size = $4, answers = $5, attendees = $6 where id = $1",
    )
    .bind(booking)
    .bind(from)
    .bind(to)
    .bind(party)
    .bind(Value::Object(answers))
    .bind(sqlx::types::Json(&attendees))
    .execute(&mut *tx)
    .await?;
    let moved = (from, to) != (starts_at, ends_at);
    passes(&mut *tx, booking).await?;
    if status != "waitlist" {
        crate::spaces::release(&mut *tx, "booking", booking).await?;
        crate::spaces::unshare(&mut *tx, space, starts_at, ends_at).await?;
        place(&mut *tx, booking).await?;
    }
    if moved {
        notify(&mut *tx, booking, "booking").await?;
    }
    Ok(())
}

/// La segreteria cambia lo stato: conferma (anche chi è in lista d'attesa, o chi doveva pagare
/// online e paga sul posto), rimette in attesa, segna che non si è presentato, annulla o rifiuta.
pub(crate) async fn set_status(
    tx: &mut PgConnection,
    booking: Uuid,
    to: &str,
    reason: &str,
    account: Uuid,
) -> Result<(), AppError> {
    let was: String = sqlx::query_scalar("select status from booking where id = $1 for update")
        .bind(booking)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    let from: &[&str] = match (to, was.as_str()) {
        ("confirmed", "waitlist") => return promote(tx, booking, true, Some(account)).await,
        ("cancelled" | "rejected", _) => {
            let reason = Some(reason.trim()).filter(|r| !r.is_empty());
            let default = if to == "rejected" {
                "Rifiutata"
            } else {
                "Annullata"
            };
            return close(tx, booking, reason.unwrap_or(default), to).await;
        }
        ("confirmed", _) => &["held", "pending", "no_show"],
        ("pending", _) => &["held", "confirmed"],
        ("no_show", _) => &["pending", "confirmed"],
        _ => return Err(invalid("stato")),
    };
    if !from.contains(&was.as_str()) {
        return Err(invalid(format!("da «{was}» non si passa a «{to}»")));
    }
    // chi doveva pagare online e la segreteria tiene: non scade più, paga sul posto
    sqlx::query(
        "update booking set status = $2, hold_expires_at = null,
                            payment_method = case when status = 'held' then 'on_site' else payment_method end
         where id = $1",
    )
    .bind(booking)
    .bind(to)
    .execute(&mut *tx)
    .await?;
    if to != "no_show" {
        notify(&mut *tx, booking, "booking").await?;
    }
    Ok(())
}

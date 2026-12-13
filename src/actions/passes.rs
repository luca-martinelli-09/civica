//! Carnet e abbonamenti (analisi M9, §18.1): un'offerta con la regola del titolo vende ingressi
//! (carnet) o un periodo senza limite (abbonamento) sugli spazi indicati. Il titolo nasce quando
//! l'iscrizione prende il posto; prenotare col titolo consuma un ingresso, annullare lo rende.

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use laravel::model::create;
use serde::Serialize;
use uuid::Uuid;

use crate::error::AppError;
use crate::models::{self, PassUse};

/// Titolo da usare: titolare, ingressi, validità, spazi, stato dell'iscrizione.
type Title = (
    Uuid,
    Option<i32>,
    NaiveDate,
    NaiveDate,
    crate::sql::Jsonb<Vec<Uuid>>,
    String,
);

#[laravel::input]
#[derive(Serialize, utoipa::ToSchema)]
pub struct PassRule {
    /// Ingressi del carnet; assente = abbonamento senza limite.
    pub units: Option<i32>,
    /// Giorni di validità dal giorno in cui nasce.
    pub valid_days: i32,
    /// Spazi su cui vale; vuoto = tutti i prenotabili.
    #[serde(default)]
    pub space_ids: Vec<Uuid>,
}

/// Il titolo dell'iscrizione che ha preso il posto, se l'offerta ne vende uno (una volta sola).
pub(crate) async fn issue(enrollment: Uuid) -> Result<(), AppError> {
    let Some(e) = models::Enrollment::find(enrollment).await? else {
        return Ok(());
    };
    let Some(rule) = models::Offer::find(e.offer_id)
        .await?
        .and_then(|o| o.pass_rule)
    else {
        return Ok(());
    };
    let person = e.person_id;
    let Ok(rule) = serde_json::from_value::<PassRule>(rule) else {
        return Ok(());
    };
    // SQL: `space_ids` è un jsonb, che il query builder non lega; una volta sola (`on conflict`)
    crate::sql::query(
        "insert into pass (enrollment_id, person_id, units_total, valid_from, valid_to, space_ids)
         values ($1, $2, $3, (now() at time zone 'Europe/Rome')::date, (now() at time zone 'Europe/Rome')::date + $4, $5) on conflict do nothing",
    )
    .bind(enrollment)
    .bind(person)
    .bind(rule.units)
    .bind(rule.valid_days)
    .bind(serde_json::json!(rule.space_ids))
    .exec()
    .await?;
    Ok(())
}

/// Consuma un ingresso del titolo per la prenotazione: della persona, valido quel giorno, sullo
/// spazio, con ingressi rimasti.
pub(crate) async fn spend(
    pass: Uuid,
    person: Uuid,
    space: Uuid,
    day: NaiveDate,
    booking: Uuid,
    units: i32,
) -> Result<(), AppError> {
    covers(pass, person, space, day, units, None).await?;
    // un ingresso per turno
    create!(PassUse {
        pass_id: pass,
        booking_id: booking,
        units: units as i16,
    })
    .await?;
    Ok(())
}

/// Gli ingressi della prenotazione spostata (altro giorno, spazio o turni).
#[derive(Serialize)]
pub(crate) struct PassMove {
    pub name: String,
    /// Un carnet (ingressi contati); se no un abbonamento.
    pub counted: bool,
    pub before: i32,
    pub after: i32,
}

/// La prenotazione col titolo cambia giorno, spazio o turni: il titolo deve valere ancora (le
/// regole di `spend`, senza contare i suoi ingressi di prima) e gli ingressi diventano uno per
/// turno. Senza titolo, niente.
pub(crate) async fn respend(
    booking: Uuid,
    person: Uuid,
    space: Uuid,
    day: NaiveDate,
    units: i32,
) -> Result<Option<PassMove>, AppError> {
    let Some(used) = PassUse::query()
        .filter(PassUse::booking_id.eq(booking))
        .first()
        .await?
    else {
        return Ok(None);
    };
    let counted = covers(used.pass_id, person, space, day, units, Some(booking)).await?;
    if i32::from(used.units) != units {
        // `pass_use` non si aggiorna (permessi): si rifà, e il registro ha prima e dopo
        PassUse::query()
            .filter(PassUse::id.eq(used.id))
            .delete()
            .await?;
        create!(PassUse {
            pass_id: used.pass_id,
            booking_id: booking,
            units: units as i16,
        })
        .await?;
    }
    // SQL: il nome dell'offerta che ha venduto il titolo, nella lingua dell'ente
    let name: String = crate::sql::query(
        "select coalesce(o.name_i18n ->> t.default_locale, o.name_i18n ->> 'it')
         from pass p join enrollment e on e.tenant_id = p.tenant_id and e.id = p.enrollment_id
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         join platform.tenant t on t.id = p.tenant_id
         where p.id = $1",
    )
    .bind(used.pass_id)
    .scalar_one()
    .await?;
    Ok(Some(PassMove {
        name,
        counted,
        before: used.units.into(),
        after: units,
    }))
}

/// Il titolo copre `units` ingressi: della persona, attivo, valido quel giorno e sullo spazio, con
/// gli ingressi rimasti (senza quelli di `except`). Dice se è un carnet.
async fn covers(
    pass: Uuid,
    person: Uuid,
    space: Uuid,
    day: NaiveDate,
    units: i32,
    except: Option<Uuid>,
) -> Result<bool, AppError> {
    let invalid = |why: &str| AppError::SpaceInvalid(why.into());
    // SQL: `for update of t` col join sull'iscrizione e `space_ids` (jsonb)
    let row: Option<Title> = crate::sql::query(
        "select t.person_id, t.units_total, t.valid_from, t.valid_to, t.space_ids, e.status
         from pass t join enrollment e on e.tenant_id = t.tenant_id and e.id = t.enrollment_id
         where t.id = $1 for update of t",
    )
    .bind(pass)
    .optional()
    .await?;
    let (owner, units_total, from, to, spaces, status) =
        row.ok_or_else(|| invalid("titolo sconosciuto"))?;
    let spaces = spaces.0;
    if owner != person || !["active", "trial"].contains(&status.as_str()) {
        return Err(invalid("il titolo è di un'altra persona o non è attivo"));
    }
    if day < from || day > to {
        return Err(invalid("il titolo non vale in quel giorno"));
    }
    if !spaces.is_empty() && !spaces.contains(&space) {
        return Err(invalid("il titolo non vale per questo spazio"));
    }
    if let Some(total) = units_total {
        let mut others = PassUse::query().filter(PassUse::pass_id.eq(pass));
        if let Some(booking) = except {
            others = others.filter(PassUse::booking_id.ne(booking));
        }
        let used: i64 = others.sum(PassUse::units).await?.unwrap_or(0);
        if used + i64::from(units) > i64::from(total) {
            return Err(invalid("ingressi del carnet finiti"));
        }
    }
    Ok(units_total.is_some())
}

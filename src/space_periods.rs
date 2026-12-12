//! Periodi di apertura e di chiusura degli spazi. L'orario normale dello spazio vale tutto l'anno;
//! un periodo di apertura lo sostituisce nei giorni che copre, con le sue fasce (durata del turno,
//! capienza e tariffario per fascia), e un periodo di chiusura toglie i turni, come le festività
//! dell'ente se lo spazio le segue. Le date valgono con l'anno o ogni anno (conta solo giorno e
//! mese, anche a cavallo d'anno: dal 1/11 al 31/3). Fra più periodi vince il primo in elenco.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime};
use laravel::db::{self, col};
use laravel::model::create;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::error::AppError;
use crate::models;
use crate::support::time::{from_naive, to_naive};

// `db::Json`: nel corpo delle impostazioni si valida come il JSON che diventa (ha date chrono)
#[derive(Serialize, Deserialize, Clone, laravel::db::Json, utoipa::ToSchema)]
pub struct SpacePeriod {
    pub code: String,
    pub name: String,
    /// `open` o `closed`.
    pub kind: String,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
    /// Ogni anno: contano solo giorno e mese.
    #[serde(default)]
    pub yearly: bool,
    /// Per l'apertura: `{"mo": [{"from": "09:00", "to": "12:00", "minutes": 30, "capacity": 20,
    /// "price_list": "museo"}]}`; durata, capienza e tariffario facoltativi.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub hours: Value,
    /// Il tariffario del periodo (codice), per le fasce che non ne hanno uno.
    #[serde(default)]
    pub price_list: Option<String>,
}

/// Una fascia di un giorno, con le regole già risolte.
#[derive(Clone)]
pub(crate) struct Band {
    pub from: NaiveTime,
    pub to: NaiveTime,
    pub minutes: i64,
    /// Posti per turno, se lo spazio è condiviso.
    pub capacity: Option<i32>,
    pub price_list: Option<String>,
    /// Tutto il giorno: un turno solo, dalla mezzanotte alla mezzanotte dopo.
    pub all_day: bool,
}

impl Band {
    /// Gli inizi dei turni della fascia, in ora locale.
    pub fn starts(&self, day: NaiveDate) -> Vec<NaiveDateTime> {
        if self.all_day {
            return vec![day.and_time(NaiveTime::MIN)];
        }
        let (mut at, end) = (day.and_time(self.from), day.and_time(self.to));
        let step = Duration::minutes(self.minutes.max(5));
        let mut out = vec![];
        while at + step <= end {
            out.push(at);
            at += step;
        }
        out
    }
}

const DAYS: [&str; 7] = ["mo", "tu", "we", "th", "fr", "sa", "su"];

fn time(v: &Value) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(v.as_str()?, "%H:%M").ok()
}

/// La fascia di tutto il giorno: `{"all_day": true}`, senza orari.
fn all_day(b: &Value) -> bool {
    b.get("all_day").and_then(Value::as_bool) == Some(true)
}

/// I minuti del giorno italiano: 1380 e 1500 nei giorni del cambio d'ora.
pub(crate) fn day_minutes(day: NaiveDate) -> i64 {
    use chrono::TimeZone as _;
    let midnight = |d: NaiveDate| {
        chrono_tz::Europe::Rome
            .from_local_datetime(&d.and_time(NaiveTime::MIN))
            .earliest()
    };
    match (midnight(day), midnight(day + Duration::days(1))) {
        (Some(a), Some(b)) => (b - a).num_minutes(),
        _ => 1440,
    }
}

/// Le fasce di un giorno da un orario: `[["09:00", "12:00"]]` (l'orario normale) o con gli
/// oggetti dei periodi.
fn bands_of<'a>(hours: &'a Value, key: &str) -> Vec<(NaiveTime, NaiveTime, &'a Value)> {
    hours
        .get(key)
        .and_then(Value::as_array)
        .map(|list| {
            list.iter()
                .filter_map(|b| match b {
                    Value::Array(pair) => Some((time(pair.first()?)?, time(pair.get(1)?)?, b)),
                    Value::Object(_) if all_day(b) => {
                        Some((NaiveTime::MIN, NaiveTime::from_hms_opt(23, 59, 59)?, b))
                    }
                    Value::Object(o) => Some((time(o.get("from")?)?, time(o.get("to")?)?, b)),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Il periodo copre il giorno: con l'anno fra le due date, ogni anno fra giorno e mese.
pub(crate) fn covers(starts: NaiveDate, ends: NaiveDate, yearly: bool, day: NaiveDate) -> bool {
    if !yearly {
        return starts <= day && day <= ends;
    }
    let md = |d: NaiveDate| (d.month(), d.day());
    let (from, to, d) = (md(starts), md(ends), md(day));
    if from <= to {
        from <= d && d <= to
    } else {
        d >= from || d <= to
    }
}

/// Il codice del tariffario, se c'è.
async fn list_code(list: Option<Uuid>) -> Result<Option<String>, AppError> {
    Ok(match list {
        Some(id) => {
            db::table("price_list")
                .filter(col("id").eq(id))
                .value("code")
                .await?
        }
        None => None,
    })
}

/// I periodi dello spazio col codice del tariffario, nell'ordine in cui contano.
async fn periods_of(space: Uuid) -> Result<Vec<SpacePeriod>, AppError> {
    #[derive(db::FromRow)]
    struct Row {
        code: String,
        name: String,
        kind: String,
        starts_on: Date,
        ends_on: Date,
        yearly: bool,
        hours: Value,
        price_list: Option<String>,
    }
    let rows: Vec<Row> = db::table("space_period as p")
        .left_join("price_list as l", col("l.id").eq(col("p.price_list_id")))
        .select([
            "p.code",
            "p.name",
            "p.kind",
            "p.starts_on",
            "p.ends_on",
            "p.yearly",
        ])
        .add_select(["p.hours", "l.code as price_list"])
        .filter(col("p.space_id").eq(space))
        .order_by("p.sort")
        .order_by("p.code")
        .get()
        .await?;
    Ok(rows
        .into_iter()
        .map(|r| SpacePeriod {
            code: r.code,
            name: r.name,
            kind: r.kind,
            starts_on: to_naive(r.starts_on),
            ends_on: to_naive(r.ends_on),
            yearly: r.yearly,
            hours: r.hours,
            price_list: r.price_list,
        })
        .collect())
}

/// Quel che decide le fasce dei giorni di uno spazio, letto una volta per più giorni.
pub(crate) struct Schedule {
    bookable: bool,
    /// Le festività dell'ente, se lo spazio le segue.
    holidays: Vec<(NaiveDate, NaiveDate)>,
    periods: Vec<SpacePeriod>,
    opening_hours: Value,
    shared: Option<i32>,
    space_list: Option<String>,
    slot_minutes: i64,
}

impl Schedule {
    pub(crate) async fn load(space: Uuid, slot_minutes: i64) -> Result<Self, AppError> {
        let Some(s) = models::Space::find(space).await? else {
            return Ok(Self {
                bookable: false,
                holidays: vec![],
                periods: vec![],
                opening_hours: Value::Null,
                shared: None,
                space_list: None,
                slot_minutes,
            });
        };
        let holidays: Vec<(Date, Date)> = if s.closed_on_holidays {
            db::table("holiday")
                .select(["starts_on", "ends_on"])
                .get()
                .await?
        } else {
            vec![]
        };
        Ok(Self {
            bookable: ["published", "hidden"].contains(&s.booking_status.as_str()),
            holidays: holidays
                .into_iter()
                .map(|(a, b)| (to_naive(a), to_naive(b)))
                .collect(),
            periods: periods_of(space).await?,
            shared: s.shared_capacity,
            space_list: list_code(s.price_list_id).await?,
            opening_hours: s.opening_hours.unwrap_or_default(),
            slot_minutes,
        })
    }

    /// Le fasce del giorno: niente se lo spazio non si prenota, è chiuso per un periodo o per una
    /// festività; altrimenti quelle del primo periodo di apertura che lo copre, o l'orario normale.
    pub(crate) fn day(&self, day: NaiveDate) -> Vec<Band> {
        if !self.bookable || self.holidays.iter().any(|&(a, b)| a <= day && day <= b) {
            return vec![];
        }
        let covering: Vec<&SpacePeriod> = self
            .periods
            .iter()
            .filter(|p| covers(p.starts_on, p.ends_on, p.yearly, day))
            .collect();
        if covering.iter().any(|p| p.kind == "closed") {
            return vec![];
        }
        let key = DAYS[day.weekday().num_days_from_monday() as usize];
        let (hours, period_list) = match covering.into_iter().find(|p| p.kind == "open") {
            Some(p) => (&p.hours, p.price_list.clone()),
            None => (&self.opening_hours, None),
        };
        bands_of(hours, key)
            .into_iter()
            .filter(|(from, to, _)| from < to)
            .map(|(from, to, b)| Band {
                from,
                to,
                minutes: if all_day(b) {
                    day_minutes(day)
                } else {
                    b.get("minutes")
                        .and_then(Value::as_i64)
                        .unwrap_or(self.slot_minutes)
                },
                // la capienza della fascia vale solo per gli spazi condivisi
                capacity: self.shared.map(|cap| {
                    b.get("capacity")
                        .and_then(Value::as_i64)
                        .map_or(cap, |c| c as i32)
                }),
                price_list: b
                    .get("price_list")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
                    .or_else(|| period_list.clone())
                    .or_else(|| self.space_list.clone()),
                all_day: all_day(b),
            })
            .collect()
    }
}

/// Le fasce di un giorno (vedi [`Schedule::day`]).
pub(crate) async fn day_plan(
    space: Uuid,
    day: NaiveDate,
    slot_minutes: i64,
) -> Result<Vec<Band>, AppError> {
    Ok(Schedule::load(space, slot_minutes).await?.day(day))
}

/// La fascia che contiene l'inizio di un turno.
pub(crate) fn band_at(plan: &[Band], local: NaiveDateTime) -> Option<&Band> {
    let t = local.time();
    plan.iter().find(|b| b.from <= t && t < b.to)
}

/// I periodi dello spazio, nell'ordine in cui contano.
pub(crate) async fn of_space(space: Uuid) -> Result<Vec<SpacePeriod>, AppError> {
    periods_of(space).await
}

/// Periodi validi: codici, date, fasce in ordine con durata, capienza e tariffari che esistono.
pub(crate) fn check(periods: &[SpacePeriod], lists: &[String]) -> Result<(), String> {
    for (n, p) in periods.iter().enumerate() {
        let slug = !p.code.is_empty()
            && p.code
                .chars()
                .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '-' || x == '_');
        if !slug || p.name.trim().is_empty() || periods[..n].iter().any(|x| x.code == p.code) {
            return Err(format!("periodo {}: codice e nome", n + 1));
        }
        if !["open", "closed"].contains(&p.kind.as_str()) {
            return Err(format!("periodo {}: apertura o chiusura", p.name));
        }
        if !p.yearly && p.ends_on < p.starts_on {
            return Err(format!("periodo {}: la fine prima dell'inizio", p.name));
        }
        let known = |code: &str| lists.iter().any(|l| l == code);
        if p.price_list.as_deref().is_some_and(|c| !known(c)) {
            return Err(format!("periodo {}: tariffario sconosciuto", p.name));
        }
        if p.kind == "closed" {
            continue;
        }
        let Some(hours) = p.hours.as_object() else {
            return Err(format!("periodo {}: fasce", p.name));
        };
        for (key, list) in hours {
            if !DAYS.contains(&key.as_str()) {
                return Err(format!("periodo {}: giorno {key}", p.name));
            }
            let bands = list
                .as_array()
                .ok_or(format!("periodo {}: fasce", p.name))?;
            let mut last: Option<NaiveTime> = None;
            for b in bands {
                if all_day(b) && bands.len() > 1 {
                    return Err(format!("periodo {}: tutto il giorno da solo", p.name));
                }
                let (Some(from), Some(to)) = (if all_day(b) {
                    (Some(NaiveTime::MIN), NaiveTime::from_hms_opt(23, 59, 59))
                } else {
                    (b.get("from").and_then(time), b.get("to").and_then(time))
                }) else {
                    return Err(format!("periodo {}: orari della fascia", p.name));
                };
                if from >= to || last.is_some_and(|l| from < l) {
                    return Err(format!(
                        "periodo {}: fasce in ordine e senza sovrapporsi",
                        p.name
                    ));
                }
                last = Some(to);
                let minutes = b.get("minutes").and_then(Value::as_i64);
                if minutes.is_some_and(|m| !(5..=1440).contains(&m)) {
                    return Err(format!("periodo {}: durata del turno", p.name));
                }
                if b.get("capacity")
                    .and_then(Value::as_i64)
                    .is_some_and(|c| c < 1)
                {
                    return Err(format!("periodo {}: capienza", p.name));
                }
                if b.get("price_list")
                    .and_then(Value::as_str)
                    .is_some_and(|c| !known(c))
                {
                    return Err(format!("periodo {}: tariffario sconosciuto", p.name));
                }
            }
        }
    }
    Ok(())
}

/// Sostituisce i periodi dello spazio con questi, in quest'ordine.
pub(crate) async fn save(space: Uuid, periods: &[SpacePeriod]) -> Result<(), AppError> {
    models::SpacePeriod::query()
        .filter(models::SpacePeriod::space_id.eq(space))
        .delete()
        .await?;
    for (sort, p) in periods.iter().enumerate() {
        let price_list_id: Option<Uuid> = match &p.price_list {
            Some(code) => {
                db::table("price_list")
                    .filter(col("code").eq(code))
                    .value("id")
                    .await?
            }
            None => None,
        };
        create!(models::SpacePeriod {
            space_id: space,
            code: &p.code,
            name: p.name.trim(),
            kind: &p.kind,
            starts_on: from_naive(p.starts_on),
            ends_on: from_naive(p.ends_on),
            yearly: p.yearly,
            hours: if p.kind == "open" {
                p.hours.clone()
            } else {
                serde_json::json!({})
            },
            price_list_id,
            sort: sort as i16,
        })
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn periodi_con_l_anno_e_ogni_anno() {
        assert!(covers(
            d("2026-05-10"),
            d("2039-12-31"),
            false,
            d("2030-01-01")
        ));
        assert!(!covers(
            d("2026-05-10"),
            d("2039-12-31"),
            false,
            d("2026-05-09")
        ));
        // l'estate, ogni anno
        assert!(covers(
            d("2000-06-01"),
            d("2000-09-30"),
            true,
            d("2031-07-15")
        ));
        assert!(!covers(
            d("2000-06-01"),
            d("2000-09-30"),
            true,
            d("2031-10-01")
        ));
        // l'inverno a cavallo d'anno
        assert!(covers(
            d("2000-11-01"),
            d("2000-03-31"),
            true,
            d("2027-01-10")
        ));
        assert!(covers(
            d("2000-11-01"),
            d("2000-03-31"),
            true,
            d("2026-12-31")
        ));
        assert!(!covers(
            d("2000-11-01"),
            d("2000-03-31"),
            true,
            d("2027-04-01")
        ));
    }

    #[test]
    fn fasce_dei_periodi() {
        let hours =
            json!({"mo": [{"from": "09:00", "to": "10:00", "minutes": 30}, ["15:00", "16:00"]]});
        let bands = bands_of(&hours, "mo");
        assert_eq!(bands.len(), 2);
        let band = Band {
            from: bands[0].0,
            to: bands[0].1,
            minutes: 30,
            capacity: None,
            price_list: None,
            all_day: false,
        };
        assert_eq!(band.starts(d("2026-11-09")).len(), 2);
        let period = |hours: Value| SpacePeriod {
            code: "estate".into(),
            name: "Estate".into(),
            kind: "open".into(),
            starts_on: d("2026-06-01"),
            ends_on: d("2026-09-30"),
            yearly: false,
            hours,
            price_list: None,
        };
        // nei periodi le fasce sono oggetti
        assert!(check(&[period(hours)], &[]).is_err());
        let hours = json!({"mo": [{"from": "09:00", "to": "10:00", "minutes": 30, "capacity": 4}]});
        assert!(check(&[period(hours)], &[]).is_ok());
        let overlapping =
            json!({"mo": [{"from": "09:00", "to": "11:00"}, {"from": "10:00", "to": "12:00"}]});
        assert!(check(&[period(overlapping)], &[]).is_err());
        let unknown = json!({"mo": [{"from": "09:00", "to": "11:00", "price_list": "boh"}]});
        assert!(check(&[period(unknown)], &[]).is_err());
        // tutto il giorno, solo nel suo giorno
        let whole = json!({"sa": [{"all_day": true, "capacity": 50}]});
        assert!(check(&[period(whole)], &[]).is_ok());
        let mixed = json!({"sa": [{"all_day": true}, {"from": "20:00", "to": "22:00"}]});
        assert!(check(&[period(mixed)], &[]).is_err());
        let whole = json!({"sa": [{"all_day": true}]});
        let (from, to, _) = bands_of(&whole, "sa")[0];
        assert!(from < to);
    }

    #[test]
    fn giorno_intero_col_cambio_d_ora() {
        assert_eq!(day_minutes(d("2027-03-14")), 1440);
        assert_eq!(day_minutes(d("2027-03-28")), 1380);
        assert_eq!(day_minutes(d("2027-10-31")), 1500);
        let band = Band {
            from: NaiveTime::MIN,
            to: NaiveTime::from_hms_opt(23, 59, 59).unwrap(),
            minutes: 1440,
            capacity: None,
            price_list: None,
            all_day: true,
        };
        assert_eq!(
            band.starts(d("2027-03-14")),
            vec![d("2027-03-14").and_time(NaiveTime::MIN)]
        );
    }
}

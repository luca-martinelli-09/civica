//! Tariffe degli spazi (analisi M9, "Numero di persone e prezzo"): a orario, a persona o con una
//! formula, nella fascia di giorni e ore e con una condizione sui fatti della prenotazione (chi
//! prenota è socio, quante persone, quante ore…). Vince la prima che vale. Salvare crea una nuova
//! versione e ritira la precedente: la prenotazione tiene la versione con cui è nata.

use crate::sql::Fetch as _;
use chrono::{Datelike, NaiveDateTime, NaiveTime, Timelike};
use laravel::db::{self, col, values};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::conditions::{self, CatalogField, Facts, Kind};
use crate::error::AppError;

pub const DAYS: [&str; 7] = ["mo", "tu", "we", "th", "fr", "sa", "su"];

// `db::Json`: nel corpo delle impostazioni si valida come il JSON che diventa (ha orari chrono)
#[derive(Serialize, Deserialize, Clone, sqlx::FromRow, laravel::db::Json, utoipa::ToSchema)]
pub struct Rate {
    pub code: String,
    pub label: String,
    /// `per_slot`, `per_person` o `formula`.
    pub pricing_mode: String,
    /// Importo; nella formula è `base`.
    pub amount_cents: i64,
    /// Giorni in cui vale (`mo`…`su`); vuoto = tutti.
    #[serde(default)]
    #[sqlx(json(nullable))]
    pub days: Option<Vec<String>>,
    #[serde(default)]
    pub from_time: Option<NaiveTime>,
    #[serde(default)]
    pub to_time: Option<NaiveTime>,
    /// Condizione sui fatti della prenotazione (grammatica §1.1); assente = sempre.
    #[serde(default)]
    #[schema(value_type = Option<Object>)]
    pub condition: Option<Value>,
    /// Espressione per `pricing_mode = formula` (es. `base + max(0, booking.people - 4) * 500`).
    #[serde(default)]
    pub formula: Option<String>,
    /// Tetto del prezzo.
    #[serde(default)]
    pub max_amount_cents: Option<i64>,
    /// Versione delle tariffe dello spazio (in lettura).
    #[serde(default)]
    pub version: i32,
}

/// I fatti della prenotazione che condizioni e formule possono usare.
pub fn catalog() -> Vec<CatalogField> {
    [
        ("booking.people", Kind::Number),
        ("booking.hours", Kind::Number),
        ("booking.start", Kind::Number),
        ("booking.day", Kind::Text),
        ("booking.date", Kind::Date),
        ("booking.member", Kind::Bool),
    ]
    .into_iter()
    .map(|(f, kind)| CatalogField {
        field: f.into(),
        kind,
        param: None,
        label: None,
    })
    .collect()
}

/// I fatti di un orario: persone, durata, ora d'inizio (17.5 = 17:30), giorno, data e se chi
/// prenota è socio dell'entità.
pub fn facts(local: NaiveDateTime, minutes: i64, people: i32, member: bool) -> Facts {
    let start = f64::from(local.hour()) + f64::from(local.minute()) / 60.0;
    Facts::from([
        ("booking.people".into(), json!(people)),
        ("booking.hours".into(), json!(minutes as f64 / 60.0)),
        ("booking.start".into(), json!(start)),
        (
            "booking.day".into(),
            json!(DAYS[local.weekday().num_days_from_monday() as usize]),
        ),
        ("booking.date".into(), json!(local.date().to_string())),
        ("booking.member".into(), json!(member)),
    ])
}

/// La persona è socia, oggi, dell'entità dello spazio.
pub(crate) async fn is_member(space: Uuid, person: Uuid) -> Result<bool, AppError> {
    Ok(db::table("membership as m")
        .join(
            "section as u",
            col("u.tenant_id").eq(col("m.tenant_id"))
                & col("u.legal_entity_id").eq(col("m.legal_entity_id")),
        )
        .join(
            "space as s",
            col("s.tenant_id").eq(col("u.tenant_id")) & col("s.section_id").eq(col("u.id")),
        )
        .filter(col("s.id").eq(space) & col("m.person_id").eq(person))
        .filter(col("m.ended_on").is_null())
        .exists()
        .await?)
}

pub(crate) async fn rates_of(space: Uuid) -> Result<Vec<Rate>, AppError> {
    // SQL: il query builder non legge il jsonb di `days` in un `Vec`
    Ok(crate::sql::query(
        "select code, label, pricing_mode, amount_cents, days, from_time, to_time, condition, formula,
                max_amount_cents, version
         from space_rate where space_id = $1 and retired_at is null order by sort, code",
    )
    .bind(space).all()
    .await?)
}

/// Controlla le tariffe prima di salvarle; la formula vuole il permesso `rate.formula`.
pub fn check(rates: &[Rate], may_formula: bool) -> Result<(), String> {
    let catalog = catalog();
    for r in rates {
        let bad = r.amount_cents < 0
            || !["per_slot", "per_person", "formula"].contains(&r.pricing_mode.as_str())
            || r.days
                .as_ref()
                .is_some_and(|d| d.iter().any(|x| !DAYS.contains(&x.as_str())))
            || r.max_amount_cents.is_some_and(|m| m < 0);
        if bad {
            return Err(format!("tariffa {}: modo, importo o giorni", r.code));
        }
        if let Some(cond) = &r.condition {
            conditions::validate(cond, &catalog)
                .map_err(|e| format!("tariffa {}: condizione {} ({})", r.code, e.code, e.path))?;
        }
        match (r.pricing_mode.as_str(), r.formula.as_deref()) {
            ("formula", Some(formula)) if may_formula => {
                crate::actions::price_rules::check_formula(formula, &catalog)
                    .map_err(|e| format!("tariffa {}: {e}", r.code))?;
            }
            ("formula", Some(_)) => {
                return Err("le formule vogliono il permesso rate.formula".into());
            }
            ("formula", None) => return Err(format!("tariffa {}: manca la formula", r.code)),
            _ => {}
        }
    }
    Ok(())
}

/// Ritira le tariffe in vigore e salva le nuove come versione successiva.
pub(crate) async fn save(space: Uuid, rates: &[Rate]) -> Result<(), AppError> {
    let previous: i32 = db::table("space_rate")
        .filter(col("space_id").eq(space))
        .max("version")
        .await?
        .unwrap_or(0);
    db::table("space_rate")
        .filter(col("space_id").eq(space) & col("retired_at").is_null())
        .update(values! { retired_at: db::raw!("now()") })
        .await?;
    for (sort, r) in rates.iter().enumerate() {
        // SQL: `days` è un jsonb, che il query builder non lega
        crate::sql::query(
            "insert into space_rate (space_id, code, label, pricing_mode, amount_cents, days, from_time, to_time, sort,
                                     condition, formula, max_amount_cents, version)
             values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(space)
        .bind(&r.code)
        .bind(r.label.trim())
        .bind(&r.pricing_mode)
        .bind(r.amount_cents)
        .bind(r.days.as_ref().map(|d| serde_json::json!(d)))
        .bind(r.from_time)
        .bind(r.to_time)
        .bind(sort as i16)
        .bind(r.condition.as_ref().filter(|c| !c.is_null()))
        .bind(r.formula.as_deref().filter(|f| !f.trim().is_empty() && r.pricing_mode == "formula"))
        .bind(r.max_amount_cents)
        .bind(previous + 1).exec()
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) if db.is_unique_violation() || db.is_check_violation() => {
                AppError::SpaceInvalid(format!("tariffa {}", r.code))
            }
            _ => e.into(),
        })?;
    }
    Ok(())
}

/// La tariffa che vale: la prima della fascia di giorno e ora d'inizio con la condizione vera.
pub fn rate_for<'a>(rates: &'a [Rate], local: NaiveDateTime, facts: &Facts) -> Option<&'a Rate> {
    let day = DAYS[local.weekday().num_days_from_monday() as usize];
    let time = local.time();
    rates.iter().find(|r| {
        r.days
            .as_ref()
            .is_none_or(|d| d.is_empty() || d.iter().any(|x| x == day))
            && r.from_time.is_none_or(|f| time >= f)
            && r.to_time.is_none_or(|t| time < t)
            && r.condition
                .as_ref()
                .is_none_or(|c| conditions::evaluate(c, facts))
    })
}

/// Il prezzo con la tariffa: a orario, a persona o dalla formula, entro il tetto. `None` se la
/// formula non dà un risultato: il turno non si prenota, invece di costare zero.
pub fn price(rate: Option<&Rate>, party: i32, facts: &Facts) -> Option<i64> {
    let Some(r) = rate else { return Some(0) };
    let raw = match r.pricing_mode.as_str() {
        "per_person" => r.amount_cents * i64::from(party),
        "formula" => crate::actions::price_rules::eval_formula(
            r.formula.as_deref().unwrap_or("0"),
            r.amount_cents,
            facts,
        )?,
        _ => r.amount_cents,
    };
    Some(raw.max(0).min(r.max_amount_cents.unwrap_or(i64::MAX)))
}

/// Cosa resta scritto sulla prenotazione: tariffa, versione e calcolo.
pub fn applied(rate: &Rate, party: i32, total: i64) -> Value {
    json!({"code": rate.code, "label": rate.label, "version": rate.version, "pricing_mode": rate.pricing_mode,
           "amount_cents": rate.amount_cents, "formula": rate.formula, "party_size": party, "total_cents": total})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rate(code: &str, mode: &str, amount: i64) -> Rate {
        Rate {
            code: code.into(),
            label: code.into(),
            pricing_mode: mode.into(),
            amount_cents: amount,
            days: None,
            from_time: None,
            to_time: None,
            condition: None,
            formula: None,
            max_amount_cents: None,
            version: 1,
        }
    }

    #[test]
    fn fascia_condizione_e_formula() {
        let at = |s: &str| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap();
        let soci = Rate {
            condition: Some(json!({"field": "booking.member", "op": "eq", "value": true})),
            ..rate("soci", "per_slot", 2000)
        };
        let sera = Rate {
            from_time: Some(NaiveTime::from_hms_opt(18, 0, 0).unwrap()),
            ..rate("sera", "per_slot", 5000)
        };
        let gruppi = Rate {
            formula: Some("base + max(0, booking.people - 4) * 500".into()),
            max_amount_cents: Some(6000),
            ..rate("gruppi", "formula", 4000)
        };
        let rates = [soci, sera, gruppi];
        let when = at("2026-11-04 19:00");
        let member = facts(when, 60, 4, true);
        assert_eq!(rate_for(&rates, when, &member).unwrap().code, "soci");
        let guest = facts(when, 60, 6, false);
        assert_eq!(rate_for(&rates, when, &guest).unwrap().code, "sera");
        let morning = at("2026-11-04 10:00");
        let six = facts(morning, 60, 6, false);
        let r = rate_for(&rates, morning, &six);
        assert_eq!(
            (r.unwrap().code.as_str(), price(r, 6, &six)),
            ("gruppi", Some(5000))
        );
        let ten = facts(morning, 60, 10, false);
        assert_eq!(
            price(rate_for(&rates, morning, &ten), 10, &ten),
            Some(6000),
            "tetto"
        );
        let rotta = Rate {
            formula: Some("base / (booking.people - 6)".into()),
            ..rate("rotta", "formula", 4000)
        };
        assert_eq!(
            price(Some(&rotta), 6, &six),
            None,
            "mai gratis per un errore"
        );
        assert!(check(&rates, false).is_err(), "formula senza permesso");
        assert!(check(&rates, true).is_ok());
    }
}

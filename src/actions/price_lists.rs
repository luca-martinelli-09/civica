//! Tariffari: più tariffe a scelta per chi prenota uno spazio, come i biglietti di un museo
//! («2 interi, 1 ridotto»). Ogni tariffa ha il prezzo a persona per turno e una condizione
//! facoltativa su chi prenota (socio, gruppo, età, iscrizioni): dal portale vale per la persona
//! per cui si prenota, dalla pagina pubblica restano solo le tariffe per tutti, la segreteria le
//! usa tutte. Uno spazio col tariffario lo usa al posto delle sue tariffe automatiche.

use crate::sql::Fetch as _;
use std::collections::HashMap;

use laravel::db::{self, col};

use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::conditions::{self, Facts};
use crate::error::AppError;
use crate::models::{self, PriceListItem};

pub(crate) fn invalid(why: impl Into<String>) -> AppError {
    AppError::SpaceInvalid(why.into())
}

#[laravel::input]
#[derive(Serialize, Clone, utoipa::ToSchema)]
pub struct PriceItem {
    pub code: String,
    pub label: String,
    /// A persona, per turno.
    pub amount_cents: i64,
    /// Sui fatti di chi prenota; assente = per tutti.
    #[serde(default)]
    #[schema(value_type = Option<Object>)]
    pub condition: Option<Value>,
    /// Posti per turno con questa tariffa (oltre a quelli dello spazio); assente = senza limite.
    #[serde(default)]
    pub capacity: Option<i32>,
}

/// Una tariffa scelta e per quante persone; in lettura anche nome e prezzo applicati.
#[laravel::input]
#[derive(Serialize, Clone, utoipa::ToSchema)]
pub struct TicketLine {
    pub code: String,
    pub quantity: i32,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub amount_cents: i64,
}

/// Una tariffa come la vede chi prenota: se vale solo per chi ne ha diritto.
#[derive(Serialize, Clone, utoipa::ToSchema)]
pub struct PriceChoice {
    pub code: String,
    pub label: String,
    pub amount_cents: i64,
    pub restricted: bool,
    /// Posti rimasti con questa tariffa nel turno; assente = senza limite.
    pub left: Option<i64>,
}

/// Le voci di un tariffario, nell'ordine.
async fn items(list: &models::PriceList) -> Result<Vec<PriceItem>, AppError> {
    Ok(list
        .items()
        .order_by(PriceListItem::sort)
        .order_by(PriceListItem::code)
        .get()
        .await?
        .into_iter()
        .map(|i| PriceItem {
            code: i.code,
            label: i.label,
            amount_cents: i.amount_cents,
            condition: i.condition,
            capacity: i.capacity,
        })
        .collect())
}

/// Il tariffario dello spazio, se ne ha uno: codice e tariffe.
pub(crate) async fn of_space(space: Uuid) -> Result<Option<(String, Vec<PriceItem>)>, AppError> {
    let list: Option<Uuid> = db::table("space")
        .filter(col("id").eq(space))
        .value::<Option<Uuid>>("price_list_id")
        .await?
        .flatten();
    let Some(list) = list else { return Ok(None) };
    let Some(list) = models::PriceList::find(list).await? else {
        return Ok(None);
    };
    let items = items(&list).await?;
    Ok(Some((list.code, items)))
}

/// Le tariffe del tariffario con questo codice (vuoto se non c'è più).
pub(crate) async fn items_of(code: &str) -> Result<Vec<PriceItem>, AppError> {
    let list = models::PriceList::query()
        .filter(models::PriceList::code.eq(code))
        .first()
        .await?;
    match list {
        Some(list) => items(&list).await,
        None => Ok(vec![]),
    }
}

/// Il tariffario del turno che inizia a `local`: della fascia, del periodo o dello spazio.
pub(crate) async fn at(
    space: Uuid,
    local: chrono::NaiveDateTime,
    slot_minutes: i64,
) -> Result<Option<(String, Vec<PriceItem>)>, AppError> {
    let plan = crate::space_periods::day_plan(space, local.date(), slot_minutes).await?;
    let Some(code) = crate::space_periods::band_at(&plan, local).and_then(|b| b.price_list.clone())
    else {
        return Ok(None);
    };
    let items = items_of(&code).await?;
    Ok((!items.is_empty()).then_some((code, items)))
}

/// Le tariffe come le vede chi prenota; dalla pagina pubblica solo quelle per tutti. `taken`:
/// quante persone hanno già ogni tariffa nel turno, per i posti rimasti.
pub(crate) fn choices(
    items: &[PriceItem],
    public: bool,
    taken: &HashMap<String, i64>,
) -> Vec<PriceChoice> {
    items
        .iter()
        .filter(|i| !public || i.condition.is_none())
        .map(|i| PriceChoice {
            code: i.code.clone(),
            label: i.label.clone(),
            amount_cents: i.amount_cents,
            restricted: i.condition.is_some(),
            left: i
                .capacity
                .map(|c| (i64::from(c) - taken.get(&i.code).copied().unwrap_or(0)).max(0)),
        })
        .collect()
}

/// Quante persone hanno ogni tariffa nelle prenotazioni che occupano lo spazio fra `from` e
/// `to`, tranne `except`.
pub(crate) async fn taken(
    space: Uuid,
    from: DateTime<Utc>,
    to: DateTime<Utc>,
    except: Option<Uuid>,
) -> Result<HashMap<String, i64>, AppError> {
    // SQL: righe delle tariffe applicate con `jsonb_array_elements` e intervalli che si sovrappongono
    let rows: Vec<(String, i64)> = crate::sql::query_built(&format!(
        "select l ->> 'code', sum((l ->> 'quantity')::int)::bigint
         from booking b, jsonb_array_elements(coalesce(b.rate_applied -> 'lines', '[]')) l
         where b.space_id = $1 and b.status in {} and tsrange(b.starts_at, b.ends_at) && tsrange($2::timestamptz at time zone 'UTC', $3::timestamptz at time zone 'UTC')
           and ($4::uuid is null or b.id <> $4)
         group by 1",
        crate::booking_flow::ACTIVE
    ))
    .bind(space)
    .bind(from)
    .bind(to)
    .bind(except).all()
    .await?;
    Ok(rows.into_iter().collect())
}

/// Chi sceglie le tariffe: la segreteria (tutte), una persona coi suoi fatti, o chi prenota
/// senza account (solo quelle per tutti).
pub(crate) enum Who<'a> {
    Office,
    Person(&'a Facts),
    Anonymous,
}

/// Le tariffe scelte, con nome e prezzo: ognuna del tariffario, almeno una persona, e ammessa
/// per chi prenota.
pub(crate) fn priced(
    items: &[PriceItem],
    lines: &[TicketLine],
    who: &Who,
) -> Result<Vec<TicketLine>, String> {
    let lines: Vec<&TicketLine> = lines.iter().filter(|l| l.quantity != 0).collect();
    if lines.is_empty() {
        return Err("scegli almeno una tariffa".into());
    }
    let mut out: Vec<TicketLine> = vec![];
    for l in lines {
        let item = items
            .iter()
            .find(|i| i.code == l.code)
            .ok_or_else(|| format!("tariffa sconosciuta: {}", l.code))?;
        if !(0..=500).contains(&l.quantity) || out.iter().any(|o| o.code == l.code) {
            return Err(format!("quantità della tariffa {}", item.label));
        }
        let allowed = match (&item.condition, who) {
            (None, _) | (Some(_), Who::Office) => true,
            (Some(cond), Who::Person(facts)) => conditions::evaluate(cond, facts),
            (Some(_), Who::Anonymous) => false,
        };
        if !allowed {
            return Err(format!(
                "la tariffa «{}» non vale per chi prenota",
                item.label
            ));
        }
        out.push(TicketLine {
            code: item.code.clone(),
            quantity: l.quantity,
            label: item.label.clone(),
            amount_cents: item.amount_cents,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn items() -> Vec<PriceItem> {
        vec![
            PriceItem {
                code: "intero".into(),
                label: "Intero".into(),
                amount_cents: 1000,
                condition: None,
                capacity: None,
            },
            PriceItem {
                code: "soci".into(),
                label: "Soci".into(),
                amount_cents: 600,
                condition: Some(json!({"field": "person.is_member", "op": "eq", "value": true})),
                capacity: None,
            },
        ]
    }

    #[test]
    fn tariffe_scelte_e_ammesse() {
        let line = |code: &str, quantity| TicketLine {
            code: code.into(),
            quantity,
            label: String::new(),
            amount_cents: 0,
        };
        let member = Facts::from([("person.is_member".into(), json!(true))]);
        let other = Facts::from([("person.is_member".into(), json!(false))]);
        let both = [line("intero", 2), line("soci", 1)];
        let ok = priced(&items(), &both, &Who::Person(&member)).unwrap();
        assert_eq!(
            ok.iter()
                .map(|l| l.amount_cents * i64::from(l.quantity))
                .sum::<i64>(),
            2600
        );
        assert!(priced(&items(), &both, &Who::Person(&other)).is_err());
        assert!(priced(&items(), &both, &Who::Anonymous).is_err());
        assert!(priced(&items(), &both, &Who::Office).is_ok());
        assert!(priced(&items(), &[line("intero", 0)], &Who::Office).is_err());
        assert!(priced(&items(), &[line("ridotto", 1)], &Who::Office).is_err());
        assert!(priced(&items(), &[line("intero", -1)], &Who::Office).is_err());
        assert_eq!(
            choices(&items(), true, &HashMap::new()).len(),
            1,
            "dal sito solo le tariffe per tutti"
        );
        let mut vip = items();
        vip[0].capacity = Some(20);
        let taken = HashMap::from([("intero".to_owned(), 18)]);
        assert_eq!(
            choices(&vip, false, &taken)[0].left,
            Some(2),
            "posti rimasti"
        );
    }
}

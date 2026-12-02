//! Tariffari: più tariffe a scelta per chi prenota uno spazio, come i biglietti di un museo
//! («2 interi, 1 ridotto»). Ogni tariffa ha il prezzo a persona per turno e una condizione
//! facoltativa su chi prenota (socio, gruppo, età, iscrizioni): dal portale vale per la persona
//! per cui si prenota, dalla pagina pubblica restano solo le tariffe per tutti, la segreteria le
//! usa tutte. Uno spazio col tariffario lo usa al posto delle sue tariffe automatiche.

use crate::sql::Fetch as _;
use std::collections::HashMap;

use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::conditions::{self, Facts};
use crate::error::{AppError, ErrorBody};
use crate::permissions::STRUCTURE_MANAGE;

fn invalid(why: impl Into<String>) -> AppError {
    AppError::SpaceInvalid(why.into())
}

#[derive(Serialize, Deserialize, Clone, utoipa::ToSchema)]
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

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PriceList {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub revenue_nature_code: String,
    #[sqlx(json)]
    pub items: Vec<PriceItem>,
    /// Spazi che lo usano.
    pub spaces: i64,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PriceListInput {
    pub code: String,
    pub name: String,
    #[serde(default = "nature")]
    pub revenue_nature_code: String,
    pub items: Vec<PriceItem>,
}

fn nature() -> String {
    "specific_consideration".into()
}

/// Una tariffa scelta e per quante persone; in lettura anche nome e prezzo applicati.
#[derive(Serialize, Deserialize, Clone, utoipa::ToSchema)]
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

const LISTS: &str = "select l.id, l.code, l.name, l.revenue_nature_code,
        coalesce((select jsonb_agg(jsonb_build_object('code', i.code, 'label', i.label, 'amount_cents', i.amount_cents,
                                                      'condition', i.condition, 'capacity', i.capacity) order by i.sort, i.code)
                  from price_list_item i where i.price_list_id = l.id), '[]') as items,
        (select count(*) from space s where s.price_list_id = l.id
                or exists (select 1 from space_period p where p.space_id = s.id
                           and (p.price_list_id = l.id
                                or jsonb_path_exists(p.hours, '$.*[*] ? (@.price_list == $c)', jsonb_build_object('c', l.code))))) as spaces
     from price_list l";

/// I tariffari dell'ente. Basta l'accesso: servono anche allo sportello.
#[utoipa::path(get, path = "/price-lists", tag = "bookings", security(("session" = [])),
    responses((status = 200, body = Vec<PriceList>)))]
pub async fn list(_current: CurrentAccount) -> Result<Json<Vec<PriceList>>, AppError> {
    let rows = crate::sql::query_built(&format!("{LISTS} order by l.name"))
        .all()
        .await?;
    Ok(Json(rows))
}

fn slug(c: &str) -> bool {
    !c.is_empty()
        && c.chars()
            .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '-' || x == '_')
}

async fn check(locale: &str, p: &PriceListInput) -> Result<(), AppError> {
    if !slug(&p.code) || p.name.trim().is_empty() {
        return Err(invalid("codice e nome del tariffario"));
    }
    if p.items.is_empty() {
        return Err(invalid("almeno una tariffa"));
    }
    let catalog = conditions::catalog(locale).await?;
    for (n, i) in p.items.iter().enumerate() {
        if !slug(&i.code)
            || i.label.trim().is_empty()
            || i.amount_cents < 0
            || i.capacity.is_some_and(|c| c < 1)
        {
            return Err(invalid(format!("tariffa {}: codice, nome e prezzo", n + 1)));
        }
        if p.items[..n].iter().any(|x| x.code == i.code) {
            return Err(invalid(format!("tariffa {}: codice ripetuto", i.code)));
        }
        if let Some(cond) = &i.condition {
            conditions::validate(cond, &catalog).map_err(|e| {
                invalid(format!(
                    "tariffa {}: condizione {} ({})",
                    i.code, e.code, e.path
                ))
            })?;
        }
    }
    Ok(())
}

async fn save(id: Uuid, p: &PriceListInput) -> Result<(), AppError> {
    let codes: Vec<&str> = p.items.iter().map(|i| i.code.as_str()).collect();
    crate::sql::query("delete from price_list_item where price_list_id = $1 and code <> all($2)")
        .bind(id)
        .bind(&codes)
        .exec()
        .await?;
    for (sort, i) in p.items.iter().enumerate() {
        crate::sql::query(
            "insert into price_list_item (price_list_id, code, label, amount_cents, condition, sort, capacity)
             values ($1, $2, $3, $4, $5, $6, $7)
             on conflict (tenant_id, price_list_id, code) do update
             set label = excluded.label, amount_cents = excluded.amount_cents, condition = excluded.condition,
                 sort = excluded.sort, capacity = excluded.capacity",
        )
        .bind(id)
        .bind(&i.code)
        .bind(i.label.trim())
        .bind(i.amount_cents)
        .bind(&i.condition)
        .bind(sort as i16)
        .bind(i.capacity).exec()
        .await?;
    }
    Ok(())
}

fn db_error(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        Some(db) if db.is_foreign_key_violation() => {
            invalid("natura dell'entrata sconosciuta, o tariffario usato da uno spazio")
        }
        _ => e.into(),
    }
}

/// Nuovo tariffario. Permesso `structure.manage`.
#[utoipa::path(post, path = "/price-lists", tag = "bookings", request_body = PriceListInput,
    security(("session" = [])),
    responses((status = 201, body = PriceList), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`code.taken`")))]
pub async fn create(
    current: CurrentAccount,
    Json(p): Json<PriceListInput>,
) -> Result<(StatusCode, Json<PriceList>), AppError> {
    current.require(STRUCTURE_MANAGE).await?;
    check(&current.tenant.default_locale, &p).await?;
    let id: Uuid = crate::sql::query(
        "insert into price_list (code, name, revenue_nature_code) values ($1, $2, $3) returning id",
    )
    .bind(&p.code)
    .bind(p.name.trim())
    .bind(&p.revenue_nature_code)
    .scalar_one()
    .await
    .map_err(db_error)?;
    save(id, &p).await?;
    let made = crate::sql::query_built(&format!("{LISTS} where l.id = $1"))
        .bind(id)
        .one()
        .await?;
    Ok((StatusCode::CREATED, Json(made)))
}

/// Modifica un tariffario: le prenotazioni già fatte tengono il prezzo di allora. Permesso
/// `structure.manage`.
#[utoipa::path(put, path = "/price-lists/{id}", tag = "bookings", params(("id" = Uuid, Path)),
    request_body = PriceListInput, security(("session" = [])),
    responses((status = 200, body = PriceList), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(p): Json<PriceListInput>,
) -> Result<Json<PriceList>, AppError> {
    current.require(STRUCTURE_MANAGE).await?;
    check(&current.tenant.default_locale, &p).await?;
    let done = crate::sql::query(
        "update price_list set name = $2, revenue_nature_code = $3 where id = $1",
    )
    .bind(id)
    .bind(p.name.trim())
    .bind(&p.revenue_nature_code)
    .exec()
    .await
    .map_err(db_error)?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    save(id, &p).await?;
    let made = crate::sql::query_built(&format!("{LISTS} where l.id = $1"))
        .bind(id)
        .one()
        .await?;
    Ok(Json(made))
}

/// Toglie un tariffario che nessuno spazio usa. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/price-lists/{id}", tag = "bookings", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid`: usato da uno spazio"),
              (status = 404, body = ErrorBody)))]
pub async fn remove(current: CurrentAccount, Path(id): Path<Uuid>) -> Result<StatusCode, AppError> {
    current.require(STRUCTURE_MANAGE).await?;
    let used: bool = crate::sql::query(
        "select exists (select 1 from space_period p join price_list l on l.id = $1
                        where p.price_list_id = l.id
                           or jsonb_path_exists(p.hours, '$.*[*] ? (@.price_list == $c)', jsonb_build_object('c', l.code)))",
    )
    .bind(id).scalar_one()
    .await?;
    if used {
        return Err(invalid("il tariffario è usato da un periodo di uno spazio"));
    }
    let done = crate::sql::query("delete from price_list where id = $1")
        .bind(id)
        .exec()
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) if db.is_foreign_key_violation() => {
                invalid("il tariffario è usato da uno spazio")
            }
            _ => e.into(),
        })?;
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Il tariffario dello spazio, se ne ha uno: codice e tariffe.
pub(crate) async fn of_space(space: Uuid) -> Result<Option<(String, Vec<PriceItem>)>, AppError> {
    let row: Option<(String, sqlx::types::Json<Vec<PriceItem>>)> = crate::sql::query(
        "select l.code,
                coalesce((select jsonb_agg(jsonb_build_object('code', i.code, 'label', i.label, 'amount_cents', i.amount_cents,
                                                              'condition', i.condition, 'capacity', i.capacity) order by i.sort, i.code)
                          from price_list_item i where i.price_list_id = l.id), '[]')
         from space s join price_list l on l.tenant_id = s.tenant_id and l.id = s.price_list_id
         where s.id = $1",
    )
    .bind(space).optional()
    .await?;
    Ok(row.map(|(code, items)| (code, items.0)))
}

/// Le tariffe del tariffario con questo codice (vuoto se non c'è più).
pub(crate) async fn items_of(code: &str) -> Result<Vec<PriceItem>, AppError> {
    let items: Option<sqlx::types::Json<Vec<PriceItem>>> = crate::sql::query(
        "select coalesce((select jsonb_agg(jsonb_build_object('code', i.code, 'label', i.label, 'amount_cents', i.amount_cents,
                                                              'condition', i.condition, 'capacity', i.capacity) order by i.sort, i.code)
                          from price_list_item i where i.price_list_id = l.id), '[]')
         from price_list l where l.code = $1",
    )
    .bind(code).scalar_optional()
    .await?;
    Ok(items.map(|i| i.0).unwrap_or_default())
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
    let rows: Vec<(String, i64)> = crate::sql::query_built(&format!(
        "select l ->> 'code', sum((l ->> 'quantity')::int)::bigint
         from booking b, jsonb_array_elements(coalesce(b.rate_applied -> 'lines', '[]')) l
         where b.space_id = $1 and b.status in {} and tstzrange(b.starts_at, b.ends_at) && tstzrange($2, $3)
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
        if l.quantity < 0 || out.iter().any(|o| o.code == l.code) {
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

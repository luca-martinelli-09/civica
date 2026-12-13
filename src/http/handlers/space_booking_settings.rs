//! Le impostazioni di prenotazione di uno spazio: prenotabilità, orari, regole, tariffe, periodi e
//! modulo.

use crate::http::Valid;
use crate::sql::Fetch as _;
use chrono::NaiveTime;
use laravel::db::{self, col};
use laravel::http::{Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::bookings::{BookingRules, clean_tags, invalid};
use crate::actions::conditions;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::forms::ParticipationForm;
use crate::models::SpacePolicy;
use crate::permissions::has;
use crate::space_rates::{Rate, rates_of};

const DAYS: [&str; 7] = ["mo", "tu", "we", "th", "fr", "sa", "su"];

/// Le tipologie degli spazi, solo per mostrarli.
const KINDS: [&str; 8] = [
    "room",
    "court",
    "museum",
    "tour",
    "event",
    "parking",
    "restaurant",
    "other",
];

#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, utoipa::ToSchema)]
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

fn registered() -> String {
    "registered".into()
}

#[derive(sqlx::FromRow)]
struct SettingsRow {
    booking_status: String,
    kind: String,
    description: Option<String>,
    location: Option<String>,
    #[sqlx(json)]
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
#[utoipa::path(get, path = "/spaces/{space}/booking-settings", tag = "bookings", params(("space" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = BookingSettings), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(space): Params<Uuid>,
) -> laravel::Result<Json<BookingSettings>> {
    current.authorize(SpacePolicy::manage, ()).await?;
    // SQL: `tags` è un jsonb, che i modelli non hanno
    let s: SettingsRow = crate::sql::query(
        "select booking_status, kind, description, location, tags, party_min, party_max, opening_hours, booking_rules, booking_form, booking_access,
                booking_condition, shared_capacity, (select l.code from price_list l where l.id = space.price_list_id) as price_list,
                closed_on_holidays, codes_per_person
         from space where id = $1",
    )
    .bind(space).optional()
    .await?
    .ok_or(AppError::NotFound)?;
    let rates = rates_of(space).await?;
    let periods = crate::space_periods::of_space(space).await?;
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
#[utoipa::path(put, path = "/spaces/{space}/booking-settings", tag = "bookings", params(("space" = Uuid, Path)),
    request_body = BookingSettings, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)")))]
pub async fn update(
    current: CurrentAccount,
    Params(space): Params<Uuid>,
    Valid(s): Valid<BookingSettings>,
) -> laravel::Result<NoContent> {
    if let Some(hours) = &s.opening_hours {
        hours_ok(hours).map_err(invalid)?;
    }
    s.form.check().map_err(invalid)?;
    if !["draft", "published", "hidden", "closed", "cancelled"].contains(&s.status.as_str()) {
        return Err(invalid("stato").into());
    }
    if !KINDS.contains(&s.kind.as_str()) {
        return Err(invalid("tipologia").into());
    }
    if !["public", "registered", "members"].contains(&s.access.as_str()) {
        return Err(invalid("chi può prenotare").into());
    }
    if let Some(r) = &s.booking_rules {
        if !["each", "once", "formula"].contains(&r.run_pricing.as_str()) {
            return Err(invalid("prezzo di più turni").into());
        }
        if r.max_per_person.is_some_and(|n| n < 1)
            || r.min_advance_hours < 0
            || r.reschedule_hours.is_some_and(|h| h < 0)
        {
            return Err(invalid("limite per persona, anticipo minimo o cambio data").into());
        }
        if !["confirmed", "pending"].contains(&r.default_status.as_str()) {
            return Err(invalid("stato predefinito").into());
        }
        if !crate::actions::signatures::RULES.contains(&r.guardian_signature_rule.as_str()) {
            return Err(invalid("firme dei tutori").into());
        }
        if r.payment_methods.is_empty()
            || r.payment_methods
                .iter()
                .any(|m| !["online", "on_site"].contains(&m.as_str()))
        {
            return Err(invalid("metodi di pagamento").into());
        }
    }
    if matches!((s.shared_capacity, s.party_max), (Some(cap), Some(max)) if max > cap) {
        return Err(invalid("le persone di una prenotazione superano i posti condivisi").into());
    }
    current.authorize(SpacePolicy::manage, ()).await?;
    if let Some(cond) = &s.condition {
        let catalog = conditions::catalog(&current.tenant.default_locale).await?;
        conditions::validate(cond, &catalog)
            .map_err(|err| invalid(format!("condizione: {} {}", err.path, err.code)))?;
    }
    let may_formula = has(current.id, crate::permissions::RATE_FORMULA).await?;
    crate::space_rates::check(&s.rates, may_formula).map_err(invalid)?;
    if let Some(r) = s
        .booking_rules
        .as_ref()
        .filter(|r| r.run_pricing == "formula")
    {
        let formula = r.run_formula.as_deref().unwrap_or_default();
        if formula.trim().is_empty() {
            return Err(invalid("manca la formula del prezzo di più turni").into());
        }
        if !may_formula {
            return Err(invalid("le formule vogliono il permesso rate.formula").into());
        }
        crate::actions::price_rules::check_formula(formula, &run_catalog())
            .map_err(|e| invalid(format!("prezzo di più turni: {e}")))?;
    }
    let price_list: Option<Uuid> = match s.price_list.as_deref().filter(|c| !c.is_empty()) {
        Some(code) => Some(
            db::table("price_list")
                .filter(col("code").eq(code))
                .value("id")
                .await?
                .ok_or_else(|| invalid("tariffario sconosciuto"))?,
        ),
        None => None,
    };
    // SQL: `tags` è un jsonb, che il query builder non lega
    let done = crate::sql::query(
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
    .bind(serde_json::json!(clean_tags(&s.tags)))
    .bind(s.codes_per_person).exec()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_check_violation() => {
            invalid("persone ammesse o posti dello spazio condiviso")
        }
        _ => e.into(),
    })?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    crate::space_rates::save(space, &s.rates).await?;
    let lists: Vec<String> = db::table("price_list").pluck("code").await?;
    crate::space_periods::check(&s.periods, &lists).map_err(invalid)?;
    crate::space_periods::save(space, &s.periods).await?;
    Ok(NoContent)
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn fasce_di_apertura() {
        assert!(hours_ok(&json!({"mo": [["16:00", "22:00"]]})).is_ok());
        assert!(hours_ok(&json!({"xx": [["16:00", "22:00"]]})).is_err());
        assert!(hours_ok(&json!({"mo": [["22:00", "16:00"]]})).is_err());
    }
}

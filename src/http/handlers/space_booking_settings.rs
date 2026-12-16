//! Le impostazioni di prenotazione di uno spazio: prenotabilità, orari, regole, tariffe, periodi e
//! modulo.

use crate::http::Valid;
use chrono::NaiveTime;
use laravel::http::{Json, NoContent};
use laravel::prelude::{Authorizable as _, Params};
use serde_json::Value;
use uuid::Uuid;

use crate::actions::bookings::BookingRules;
use crate::actions::bookings::invalid;
use crate::actions::conditions;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::SpacePolicy;
use crate::permissions::has;
use crate::space_rates::rates_of;

pub use crate::actions::data::space_booking_settings::BookingSettings;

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

/// Prenotabilità, orari, regole, tariffe e modulo di uno spazio. Permesso `structure.manage`.
#[utoipa::path(get, path = "/spaces/{space}/booking-settings", tag = "bookings", params(("space" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = BookingSettings), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(space): Params<Uuid>,
) -> laravel::Result<Json<BookingSettings>> {
    current.authorize(SpacePolicy::manage, ()).await?;
    let s = crate::actions::data::space_booking_settings::settings(space)
        .await?
        .ok_or(AppError::NotFound)?;
    let rates = rates_of(space).await?;
    let periods = crate::space_periods::of_space(space).await?;
    let mut rules: Option<BookingRules> =
        s.booking_rules.and_then(|r| serde_json::from_value(r).ok());
    if let Some(r) = &mut rules {
        r.payment_methods =
            crate::actions::payment_methods::clean(&r.payment_methods).unwrap_or_default();
    }
    Ok(Json(BookingSettings {
        status: s.booking_status,
        kind: s.kind,
        description: s.description,
        location: s.location,
        tags: s.tags,
        party_min: s.party_min,
        party_max: s.party_max,
        opening_hours: s.opening_hours,
        booking_rules: rules,
        rates,
        form: s.booking_form.0,
        access: s.booking_access,
        condition: s.booking_condition,
        shared_capacity: s.shared_capacity,
        price_list: s.price_list,
        periods,
        closed_on_holidays: s.closed_on_holidays,
        codes_per_person: s.codes_per_person,
        featured: Some(s.featured),
    }))
}

/// Salva prenotabilità, orari, regole e tariffe dello spazio. Permesso `structure.manage`.
#[utoipa::path(put, path = "/spaces/{space}/booking-settings", tag = "bookings", params(("space" = Uuid, Path)),
    request_body = BookingSettings, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)")))]
pub async fn update(
    current: CurrentAccount,
    Params(space): Params<Uuid>,
    Valid(mut s): Valid<BookingSettings>,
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
    if let Some(r) = &mut s.booking_rules {
        r.payment_methods =
            crate::actions::payment_methods::clean(&r.payment_methods).map_err(invalid)?;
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
            crate::actions::data::space_booking_settings::price_list_id(code)
                .await?
                .ok_or_else(|| invalid("tariffario sconosciuto"))?,
        ),
        None => None,
    };
    let done = crate::actions::data::space_booking_settings::update(space, &s, price_list).await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    crate::space_rates::save(space, &s.rates).await?;
    let lists = crate::actions::data::space_booking_settings::price_list_codes().await?;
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

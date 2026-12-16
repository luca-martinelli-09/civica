//! Le query di `http::handlers::space_booking_settings`.

use laravel::db::{self, col};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::bookings::{BookingRules, clean_tags, invalid};
use crate::error::AppError;
use crate::forms::ParticipationForm;
use crate::space_rates::Rate;
use crate::sql::Fetch as _;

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
    /// In primo piano nella home del portale; assente = non cambia.
    #[serde(default)]
    pub featured: Option<bool>,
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

/// Le colonne di prenotazione di uno spazio.
#[derive(sqlx::FromRow)]
pub struct SettingsRow {
    pub booking_status: String,
    pub kind: String,
    pub description: Option<String>,
    pub location: Option<String>,
    #[sqlx(json)]
    pub tags: Vec<String>,
    pub party_min: Option<i32>,
    pub party_max: Option<i32>,
    pub opening_hours: Option<Value>,
    pub booking_rules: Option<Value>,
    pub booking_form: sqlx::types::Json<ParticipationForm>,
    pub booking_access: String,
    pub booking_condition: Option<Value>,
    pub shared_capacity: Option<i32>,
    pub price_list: Option<String>,
    pub closed_on_holidays: bool,
    pub codes_per_person: bool,
    pub featured: bool,
}

/// Le colonne di prenotazione dello spazio, se c'è.
pub async fn settings(space: Uuid) -> laravel::Result<Option<SettingsRow>> {
    // SQL: `tags` è un jsonb, che i modelli non hanno
    crate::sql::query(
        "select booking_status, kind, description, location, tags, party_min, party_max, opening_hours, booking_rules, booking_form, booking_access,
                booking_condition, shared_capacity, (select l.code from price_list l where l.id = space.price_list_id) as price_list,
                closed_on_holidays, codes_per_person, featured
         from space where id = $1",
    )
    .bind(space)
    .optional()
    .await
}

/// L'id del tariffario col codice dato, se c'è.
pub async fn price_list_id(code: &str) -> laravel::Result<Option<Uuid>> {
    db::table("price_list")
        .filter(col("code").eq(code))
        .value("id")
        .await
}

/// Salva le impostazioni di prenotazione dello spazio (non tariffe e periodi); quante righe ha
/// toccato. Un vincolo violato è `space.invalid`.
pub async fn update(
    space: Uuid,
    s: &BookingSettings,
    price_list: Option<Uuid>,
) -> Result<u64, AppError> {
    // SQL: `tags` è un jsonb, che il query builder non lega
    crate::sql::query(
        "update space set booking_status = $2, party_min = $3, party_max = $4, opening_hours = $5, booking_rules = $6,
                          booking_form = $7, booking_access = $8, booking_condition = $9, shared_capacity = $10,
                          price_list_id = $11, closed_on_holidays = $12, kind = $13, description = $14,
                          location = $15, tags = $16, codes_per_person = $17,
                          featured = coalesce($18, featured)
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
    .bind(s.codes_per_person)
    .bind(s.featured)
    .exec()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_check_violation() => {
            invalid("persone ammesse o posti dello spazio condiviso")
        }
        _ => e.into(),
    })
}

/// I codici dei tariffari.
pub async fn price_list_codes() -> laravel::Result<Vec<String>> {
    db::table("price_list").pluck("code").await
}

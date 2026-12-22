//! Offerte (analisi B4): corso, squadra, turno, gita, tesseramento, evento. Ognuna ha un tipo,
//! opzioni con le loro scelte (anche con posti propri e dipendenti da un'altra scelta, come il
//! laboratorio di ogni settimana del grest), requisiti con la grammatica delle condizioni e
//! finestre d'iscrizione. Le iscrizioni stanno in `enrollments`.

use crate::http::Valid;
use laravel::db::{self, values};
use laravel::http::{Created, Json, NoContent};
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::offers::{
    OfferOption, Requirement, check_condition, db_error, options_of, requirements_of, slug_ok,
};
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, OfferPolicy};
use crate::permissions::{OFFER_READ, PERSON_READ, beyond_own};

/// Più lungo non sta nella scheda dell'attività.
const MAX_PRICE_LABEL: usize = 60;

const STATUSES: [&str; 4] = ["draft", "published", "closed", "archived"];

pub use crate::actions::data::offers::Offer;

/// Offerte dell'ente, non nel cestino. Permesso `person.read` o `offer.read`; con un ruolo che arriva
/// solo a chi segue, quelle in cui insegna.
#[utoipa::path(get, path = "/offers", tag = "offers", security(("session" = [])),
    responses((status = 200, body = Vec<Offer>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Offer>>> {
    current.authorize(OfferPolicy::browse, ()).await?;
    let mut rows = crate::actions::data::offers::list(&current.tenant.default_locale).await?;
    if !beyond_own(current.id, &[PERSON_READ, OFFER_READ]).await? {
        let taught = crate::actions::data::teaching::offers(current.person_id).await?;
        rows.retain(|o| taught.contains(&o.id));
    }
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OfferInput {
    pub code: String,
    pub name: String,
    pub offer_type_id: Uuid,
    pub section_id: Uuid,
    pub season_id: Option<Uuid>,
    pub capacity: Option<i32>,
    #[serde(default = "crate::support::yes")]
    pub waitlist_enabled: bool,
    #[serde(default)]
    pub waitlist_offer_hours: Option<i32>,
    #[serde(default)]
    pub requires_approval: bool,
    pub guardian_signature_rule: Option<String>,
    /// `card`, `paypal`, `bank_transfer`, `cash`: fra quelli dell'entità; vuoto = tutti.
    #[serde(default)]
    pub payment_methods: Vec<String>,
    /// Quando ci si iscrive online: `[{from, to, condition}]`, istanti; senza `from` o `to` è aperta da
    /// quel lato, vuoto = sempre. Il periodo dell'offerta non conta.
    #[serde(default = "empty")]
    #[schema(value_type = Vec<Object>)]
    pub enrollment_windows: Value,
    #[schema(value_type = Option<NaiveDate>)]
    pub starts_on: Option<laravel::time::civil::Date>,
    #[schema(value_type = Option<NaiveDate>)]
    pub ends_on: Option<laravel::time::civil::Date>,
    pub status: String,
    /// In primo piano nella home del portale; assente = non cambia (nuova: no).
    pub featured: Option<bool>,
    /// Il testo mostrato al posto del prezzo di partenza (al più 60 caratteri); vuoto = il prezzo
    /// calcolato, assente = non cambia.
    pub price_label: Option<String>,
    /// Le schede delle attività non mostrano il prezzo; assente = non cambia (nuova: lo mostra).
    pub price_hidden: Option<bool>,
}

fn empty() -> Value {
    Value::Array(vec![])
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Saved {
    pub id: Uuid,
}

async fn check_offer(current: &CurrentAccount, o: &mut OfferInput) -> Result<String, AppError> {
    let code = o.code.trim().to_lowercase();
    if !slug_ok(&code) {
        return Err(AppError::CodeInvalid);
    }
    if o.name.trim().is_empty() {
        return Err(AppError::NameRequired);
    }
    if !STATUSES.contains(&o.status.as_str()) {
        return Err(AppError::OfferInvalid("stato".into()));
    }
    let windows = o
        .enrollment_windows
        .as_array()
        .ok_or_else(|| AppError::OfferInvalid("finestre".into()))?;
    for w in windows {
        let instant = |k: &str| match w.get(k) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v
                .as_str()
                .and_then(|s| s.parse::<chrono::DateTime<chrono::Utc>>().ok())
                .map(Some)
                .ok_or_else(|| AppError::OfferInvalid(format!("finestra: {k} non è un istante"))),
        };
        let (from, to) = (instant("from")?, instant("to")?);
        if from.is_none() && to.is_none() {
            return Err(AppError::OfferInvalid("finestra: serve from o to".into()));
        }
        if from.zip(to).is_some_and(|(from, to)| to <= from) {
            return Err(AppError::OfferInvalid("finestra: to prima di from".into()));
        }
        if let Some(cond) = w.get("condition").filter(|c| !c.is_null()) {
            check_condition(current, cond).await?;
        }
    }
    if let Some(label) = &mut o.price_label {
        *label = label.trim().to_owned();
        if label.chars().count() > MAX_PRICE_LABEL {
            return Err(AppError::OfferInvalid(
                "testo del prezzo troppo lungo".into(),
            ));
        }
    }
    o.payment_methods = crate::actions::payment_methods::clean(&o.payment_methods)
        .map_err(AppError::OfferInvalid)?;
    Ok(code)
}

/// Nuova offerta. Permesso `offer.manage`.
#[utoipa::path(post, path = "/offers", tag = "offers", request_body = OfferInput, security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`offer.invalid` (con `detail`), `structure.code_invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(mut o): Valid<OfferInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(OfferPolicy::manage, ()).await?;
    let code = check_offer(&current, &mut o).await?;
    let name_i18n = serde_json::json!({ current.tenant.default_locale.as_str(): o.name.trim() });
    let offer = create!(models::Offer {
        code,
        name_i18n,
        offer_type_id: o.offer_type_id,
        section_id: o.section_id,
        season_id: o.season_id,
        capacity: o.capacity,
        waitlist_enabled: o.waitlist_enabled,
        requires_approval: o.requires_approval,
        enrollment_windows: &o.enrollment_windows,
        starts_on: o.starts_on,
        ends_on: o.ends_on,
        status: &o.status,
        guardian_signature_rule: o
            .guardian_signature_rule
            .as_deref()
            .filter(|r| !r.is_empty()),
        waitlist_offer_hours: o.waitlist_offer_hours,
        payment_methods: serde_json::json!(o.payment_methods),
        featured: o.featured.unwrap_or(false),
        price_label: o.price_label.as_deref().filter(|l| !l.is_empty()),
        price_hidden: o.price_hidden.unwrap_or(false),
    })
    .await
    .map_err(db_error)?;
    Ok(Created(Saved { id: offer.id }))
}

/// Modifica un'offerta. Permesso `offer.manage`.
#[utoipa::path(put, path = "/offers/{offer}", tag = "offers", params(("offer" = Uuid, Path)), request_body = OfferInput,
    security(("session" = [])),
    responses((status = 204, description = "Salvata"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(mut o): Valid<OfferInput>,
) -> laravel::Result<NoContent> {
    current.authorize(OfferPolicy::manage, ()).await?;
    let code = check_offer(&current, &mut o).await?;
    let (locale, name) = (&current.tenant.default_locale, o.name.trim());
    let featured = o.featured;
    let (price_label, price_hidden) = (&o.price_label, o.price_hidden);
    // il nome nella lingua si fonde con le altre lingue nella stessa istruzione
    let done = models::Offer::query()
        .filter(models::Offer::id.eq(id) & models::Offer::is_kept())
        .update_values(values! {
            code: code,
            name_i18n: db::raw!("name_i18n || jsonb_build_object({locale}::text, {name}::text)"),
            offer_type_id: o.offer_type_id,
            section_id: o.section_id,
            season_id: o.season_id,
            capacity: o.capacity,
            waitlist_enabled: o.waitlist_enabled,
            requires_approval: o.requires_approval,
            enrollment_windows: &o.enrollment_windows,
            starts_on: o.starts_on,
            ends_on: o.ends_on,
            status: &o.status,
            guardian_signature_rule: o.guardian_signature_rule.as_deref().filter(|r| !r.is_empty()),
            waitlist_offer_hours: o.waitlist_offer_hours,
            payment_methods: serde_json::json!(o.payment_methods),
            featured: db::raw!("coalesce({featured}::boolean, featured)"),
            price_label: db::raw!("nullif(coalesce({price_label}::text, price_label), '')"),
            price_hidden: db::raw!("coalesce({price_hidden}::boolean, price_hidden)"),
        })
        .await
        .map_err(db_error)?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OfferDetail {
    pub offer: Offer,
    pub options: Vec<OfferOption>,
    /// Requisiti validi: quelli del tipo, sostituiti da quelli dell'offerta con lo stesso codice.
    pub requirements: Vec<Requirement>,
}

/// Un'offerta con opzioni, scelte (e posti occupati) e requisiti. Permesso `person.read` o `offer.read`.
#[utoipa::path(get, path = "/offers/{offer}", tag = "offers", params(("offer" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = OfferDetail), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<OfferDetail>> {
    let locale = &current.tenant.default_locale;
    current.authorize(OfferPolicy::view, &id).await?;
    let offer = crate::actions::data::offers::find(locale, id)
        .await?
        .ok_or(AppError::NotFound)?;
    let options = options_of(locale, id).await?;
    let requirements = requirements_of(locale, id).await?;
    Ok(Json(OfferDetail {
        offer,
        options,
        requirements,
    }))
}

/// Elimina un'offerta senza iscrizioni né lezioni, con prezzi, opzioni e calendari. Permesso `offer.manage`.
#[utoipa::path(delete, path = "/offers/{offer}", tag = "offers", params(("offer" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`offer.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(OfferPolicy::manage, ()).await?;
    let code = removals::code_of("offer", id).await?;
    let named = removals::named_in_conditions("person.enrolled_offers", Some(&code)).await?;
    removals::refuse_if(named, "offer.in_use")?;
    removals::remove("offer", id, "offer.in_use").await?;
    Ok(NoContent)
}

//! Offerte (analisi B4): corso, squadra, turno, gita, tesseramento, evento. Ognuna ha un tipo,
//! opzioni con le loro scelte (anche con posti propri e dipendenti da un'altra scelta, come il
//! laboratorio di ogni settimana del grest), requisiti con la grammatica delle condizioni e
//! finestre d'iscrizione. Le iscrizioni stanno in `enrollments`.

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use laravel::db::{self, values};
use laravel::http::{Created, Json, NoContent};
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Params, Valid};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::offers::{
    ALIVE, OfferOption, Requirement, check_condition, db_error, name, options_of, requirements_of,
    slug_ok,
};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, OfferPolicy};

const STATUSES: [&str; 4] = ["draft", "published", "closed", "archived"];

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Offer {
    pub id: Uuid,
    pub code: Option<String>,
    pub name: String,
    pub offer_type_id: Option<Uuid>,
    pub type_name: Option<String>,
    pub section_id: Uuid,
    pub season_id: Option<Uuid>,
    /// Posti; assente = illimitati.
    pub capacity: Option<i32>,
    pub waitlist_enabled: bool,
    /// Lista d'attesa a tempo: ore per confermare il posto liberato; assente = il posto passa subito.
    pub waitlist_offer_hours: Option<i32>,
    pub requires_approval: bool,
    /// Firme dei tutori per un minore: `one`, `one_with_declaration`, `both`; assente = dal tipo.
    pub guardian_signature_rule: Option<String>,
    /// Finestre `[ { from, to, condition } ]`, istanti ISO 8601.
    #[schema(value_type = Vec<Object>)]
    pub enrollment_windows: Value,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
    /// `draft`, `published`, `closed`, `archived`.
    pub status: String,
    /// Iscrizioni che occupano un posto.
    pub taken: i64,
    pub waitlisted: i64,
}

fn offer_select() -> String {
    format!(
        "select o.id, o.code, {} as name, o.offer_type_id, {} as type_name, o.section_id, o.season_id,
                o.capacity, o.waitlist_enabled, o.waitlist_offer_hours, o.requires_approval, o.guardian_signature_rule, o.enrollment_windows, o.starts_on, o.ends_on,
                o.status,
                (select count(*) from enrollment e where e.tenant_id = o.tenant_id and e.offer_id = o.id
                   and e.status in {ALIVE}) as taken,
                (select count(*) from enrollment e where e.tenant_id = o.tenant_id and e.offer_id = o.id
                   and e.status = 'waitlisted') as waitlisted
         from offer o left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id",
        name("o.name_i18n"),
        name("t.name_i18n")
    )
}

/// Offerte dell'ente, non nel cestino. Permesso `person.read`.
#[utoipa::path(get, path = "/offers", tag = "offers", security(("session" = [])),
    responses((status = 200, body = Vec<Offer>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Offer>>> {
    current.authorize(OfferPolicy::view_any, ()).await?;
    // SQL: posti occupati e lista d'attesa da sottoquery, nomi nella lingua dalla join col tipo
    let rows = crate::sql::query_built(&format!(
        "{} where o.deleted_at is null order by o.status = 'archived', o.starts_on desc nulls last, name",
        offer_select()
    ))
    .bind(&current.tenant.default_locale).all()
    .await?;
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
    #[serde(default = "crate::http::handlers::option_lists::yes")]
    pub waitlist_enabled: bool,
    #[serde(default)]
    pub waitlist_offer_hours: Option<i32>,
    #[serde(default)]
    pub requires_approval: bool,
    pub guardian_signature_rule: Option<String>,
    #[serde(default = "empty")]
    #[schema(value_type = Vec<Object>)]
    pub enrollment_windows: Value,
    #[schema(value_type = Option<NaiveDate>)]
    pub starts_on: Option<laravel::time::civil::Date>,
    #[schema(value_type = Option<NaiveDate>)]
    pub ends_on: Option<laravel::time::civil::Date>,
    pub status: String,
}

fn empty() -> Value {
    Value::Array(vec![])
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Saved {
    pub id: Uuid,
}

async fn check_offer(current: &CurrentAccount, o: &OfferInput) -> Result<String, AppError> {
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
        let instant = |k: &str| {
            w.get(k)
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<chrono::DateTime<chrono::Utc>>().ok())
        };
        let (Some(from), Some(to)) = (instant("from"), instant("to")) else {
            return Err(AppError::OfferInvalid("finestra: servono from e to".into()));
        };
        if to <= from {
            return Err(AppError::OfferInvalid("finestra: to prima di from".into()));
        }
        if let Some(cond) = w.get("condition").filter(|c| !c.is_null()) {
            check_condition(current, cond).await?;
        }
    }
    Ok(code)
}

/// Nuova offerta. Permesso `offer.manage`.
#[utoipa::path(post, path = "/offers", tag = "offers", request_body = OfferInput, security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`offer.invalid` (con `detail`), `structure.code_invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(o): Valid<OfferInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(OfferPolicy::manage, ()).await?;
    let code = check_offer(&current, &o).await?;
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
    Valid(o): Valid<OfferInput>,
) -> laravel::Result<NoContent> {
    current.authorize(OfferPolicy::manage, ()).await?;
    let code = check_offer(&current, &o).await?;
    let (locale, name) = (&current.tenant.default_locale, o.name.trim());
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

/// Un'offerta con opzioni, scelte (e posti occupati) e requisiti. Permesso `person.read`.
#[utoipa::path(get, path = "/offers/{offer}", tag = "offers", params(("offer" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = OfferDetail), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<OfferDetail>> {
    let locale = &current.tenant.default_locale;
    current.authorize(OfferPolicy::view_any, ()).await?;
    // SQL: come nell'elenco
    let offer = crate::sql::query_built(&format!(
        "{} where o.id = $2 and o.deleted_at is null",
        offer_select()
    ))
    .bind(locale)
    .bind(id)
    .optional()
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

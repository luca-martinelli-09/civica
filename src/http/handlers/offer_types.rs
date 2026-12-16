//! Tipi di offerta (corso, squadra, turno, gita, tesseramento, evento) con gli stati del registro
//! e delle presenze. Ogni stato dice che effetto ha: una lezione annullata dal maestro genera un
//! recupero, un allenamento saltato per infortunio non conta né come presenza né come assenza.
//! Un tipo senza stati propri eredita quelli predefiniti, con il risolutore dei livelli.

use crate::http::Valid;
use laravel::db::{self, values};
use laravel::http::{Created, Json, NoContent};
use laravel::model::create;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::offer_types::{
    AttendanceState, OccurrencePolicy, OccurrenceState, default_attendance, default_occurrence,
};
use crate::actions::removals;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::levels::{self, Level, Origin};
use crate::models::{self, OfferTypePolicy};

const DELIVERIES: [&str; 4] = ["group", "individual", "shifts", "membership"];

#[derive(Serialize, utoipa::ToSchema)]
pub struct AttendanceSetting {
    pub states: Vec<AttendanceState>,
    /// Da dove vengono: il tipo stesso o la piattaforma.
    pub origin: Origin,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OccurrenceSetting {
    pub states: Vec<OccurrenceState>,
    pub origin: Origin,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OfferType {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    /// `group`, `individual`, `shifts`, `membership`.
    pub delivery: String,
    pub active: bool,
    /// Firme dei tutori per un minore: `one`, `one_with_declaration`, `both`; assente = nessuna.
    pub guardian_signature_rule: Option<String>,
    /// Detrazione del catalogo da indicare sulle ricevute (es. `sport_i_quinquies`).
    pub deduction_rule_code: Option<String>,
    /// Effetto di una sospensione sulle rate non pagate: `shift`, `due`, `reduce`; assente = `shift`.
    pub suspension_effect: Option<String>,
    /// Regola di rimborso proposta al ritiro (`mode`, `unit`, `retention`); assente = pro-rata per giorni.
    #[schema(value_type = Option<Object>)]
    pub refund_policy: Option<Value>,
    pub occurrence_policy: Option<OccurrencePolicy>,
    pub attendance: AttendanceSetting,
    pub occurrence: OccurrenceSetting,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OfferTypeInput {
    pub code: String,
    pub name: String,
    pub delivery: String,
    #[serde(default = "crate::support::yes")]
    pub active: bool,
    pub guardian_signature_rule: Option<String>,
    #[serde(default)]
    pub deduction_rule_code: Option<String>,
    #[serde(default)]
    pub suspension_effect: Option<String>,
    #[serde(default)]
    #[schema(value_type = Option<Object>)]
    pub refund_policy: Option<Value>,
    #[serde(default)]
    pub occurrence_policy: Option<OccurrencePolicy>,
    /// Assenti = ereditati.
    pub attendance_states: Option<Vec<AttendanceState>>,
    pub occurrence_states: Option<Vec<OccurrenceState>>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OfferTypeSaved {
    pub id: Uuid,
}

pub(crate) fn platform() -> Origin {
    Origin {
        level: Level::Platform,
        id: None,
        name: "piattaforma".into(),
    }
}

fn resolve<T: serde::de::DeserializeOwned + Serialize>(
    id: Uuid,
    name: &str,
    own: Option<Value>,
    default: Vec<T>,
) -> (Vec<T>, Origin) {
    let r = levels::resolve([
        (platform(), serde_json::to_value(default).ok()),
        (
            Origin {
                level: Level::OfferType,
                id: Some(id),
                name: name.to_owned(),
            },
            own,
        ),
    ]);
    let states = serde_json::from_value(r.value).unwrap_or_default();
    (states, r.origin.unwrap_or_else(platform))
}

fn slug_ok(code: &str) -> bool {
    !code.is_empty()
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Codici unici e validi, etichette presenti; fra le presenze almeno uno stato che conta come
/// presenza, e nessuno che conti insieme come presenza e come assenza.
fn check(t: &OfferTypeInput) -> Result<String, AppError> {
    let code = t.code.trim().to_lowercase();
    if !slug_ok(&code) {
        return Err(AppError::CodeInvalid);
    }
    if t.name.trim().is_empty() {
        return Err(AppError::NameRequired);
    }
    let effect_ok = t
        .suspension_effect
        .as_deref()
        .is_none_or(|e| ["", "shift", "due", "reduce"].contains(&e));
    let policy_ok = t.occurrence_policy.as_ref().is_none_or(|p| {
        (1..=12).contains(&p.period_months)
            && p.notice_hours >= 0
            && p.max_per_period.is_none_or(|m| m > 0)
    });
    let refund_ok = t
        .refund_policy
        .as_ref()
        .is_none_or(|p| crate::actions::credit::check_refund_policy(p).is_ok());
    if !DELIVERIES.contains(&t.delivery.as_str()) || !effect_ok || !refund_ok || !policy_ok {
        return Err(AppError::OfferTypeInvalid);
    }
    let unique = |codes: Vec<&str>| {
        let mut seen = std::collections::HashSet::new();
        !codes.is_empty() && codes.iter().all(|c| slug_ok(c) && seen.insert(*c))
    };
    if let Some(states) = &t.attendance_states {
        let ok = unique(states.iter().map(|s| s.code.as_str()).collect())
            && states.iter().all(|s| {
                !s.label.trim().is_empty() && !(s.counts_as_present && s.counts_as_absence)
            })
            && states.iter().any(|s| s.counts_as_present);
        if !ok {
            return Err(AppError::OfferTypeInvalid);
        }
    }
    if let Some(states) = &t.occurrence_states {
        let ok = unique(states.iter().map(|s| s.code.as_str()).collect())
            && states.iter().all(|s| !s.label.trim().is_empty())
            && states.iter().any(|s| s.counts_as_held);
        if !ok {
            return Err(AppError::OfferTypeInvalid);
        }
    }
    Ok(code)
}

/// Tipi di offerta dell'ente, con gli stati validi e da dove vengono. Permesso `person.read`.
#[utoipa::path(get, path = "/offer-types", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<OfferType>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<OfferType>>> {
    current.authorize(OfferTypePolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    let types = models::OfferType::query()
        .order_by(models::OfferType::active.desc())
        .order_by(models::name_in(locale))
        .get()
        .await?;
    Ok(Json(
        types
            .into_iter()
            .map(|t| {
                let name = models::localized(&t.name_i18n, locale).unwrap_or_default();
                let (a, a_from) = resolve(t.id, &name, t.attendance_states, default_attendance());
                let (o, o_from) = resolve(t.id, &name, t.occurrence_states, default_occurrence());
                OfferType {
                    id: t.id,
                    code: t.code,
                    name,
                    delivery: t.delivery,
                    active: t.active,
                    guardian_signature_rule: t.guardian_signature_rule,
                    deduction_rule_code: t.deduction_rule_code,
                    suspension_effect: t
                        .suspension_policy
                        .as_ref()
                        .and_then(|p| p.get("effect")?.as_str().map(str::to_owned)),
                    refund_policy: t.refund_policy,
                    occurrence_policy: t
                        .occurrence_policy
                        .and_then(|p| serde_json::from_value(p).ok()),
                    attendance: AttendanceSetting {
                        states: a,
                        origin: a_from,
                    },
                    occurrence: OccurrenceSetting {
                        states: o,
                        origin: o_from,
                    },
                }
            })
            .collect(),
    ))
}

fn suspension_policy(t: &OfferTypeInput) -> Option<Value> {
    t.suspension_effect
        .as_deref()
        .filter(|e| !e.is_empty())
        .map(|e| serde_json::json!({"effect": e}))
}

fn json_states<T: Serialize>(states: &Option<Vec<T>>) -> Option<Value> {
    states.as_ref().and_then(|s| serde_json::to_value(s).ok())
}

fn occurrence_policy(t: &OfferTypeInput) -> Option<Value> {
    t.occurrence_policy
        .as_ref()
        .map(|p| serde_json::to_value(p).expect("json"))
}

fn code_taken(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        _ => e.into(),
    }
}

/// Nuovo tipo di offerta. Permesso `structure.manage`.
#[utoipa::path(post, path = "/offer-types", tag = "structure", request_body = OfferTypeInput,
    security(("session" = [])),
    responses((status = 201, body = OfferTypeSaved),
              (status = 400, body = ErrorBody, description = "`structure.code_invalid`, `structure.name_required`, `offer_type.invalid`"),
              (status = 409, body = ErrorBody, description = "`structure.code_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(t): Valid<OfferTypeInput>,
) -> laravel::Result<Created<OfferTypeSaved>> {
    let code = check(&t)?;
    current.authorize(OfferTypePolicy::manage, ()).await?;
    let name_i18n = serde_json::json!({ current.tenant.default_locale.as_str(): t.name.trim() });
    let created = create!(models::OfferType {
        code,
        name_i18n,
        delivery: &t.delivery,
        active: t.active,
        attendance_states: json_states(&t.attendance_states),
        occurrence_states: json_states(&t.occurrence_states),
        guardian_signature_rule: t
            .guardian_signature_rule
            .as_deref()
            .filter(|r| !r.is_empty()),
        deduction_rule_code: t.deduction_rule_code.as_deref().filter(|r| !r.is_empty()),
        suspension_policy: suspension_policy(&t),
        refund_policy: t.refund_policy.clone().filter(|p| !p.is_null()),
        occurrence_policy: occurrence_policy(&t),
    })
    .await
    .map_err(code_taken)?;
    Ok(Created(OfferTypeSaved { id: created.id }))
}

/// Modifica un tipo di offerta; stati assenti = tornano quelli ereditati. Permesso `structure.manage`.
#[utoipa::path(put, path = "/offer-types/{offer_type}", tag = "structure", params(("offer_type" = Uuid, Path)),
    request_body = OfferTypeInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    offer_type: models::OfferType,
    Valid(t): Valid<OfferTypeInput>,
) -> laravel::Result<NoContent> {
    let code = check(&t)?;
    current.authorize(OfferTypePolicy::manage, ()).await?;
    let (locale, name) = (&current.tenant.default_locale, t.name.trim());
    // il nome nella lingua si fonde con le altre lingue nella stessa istruzione
    models::OfferType::query()
        .filter(models::OfferType::id.eq(offer_type.id))
        .update_values(values! {
            code: code,
            name_i18n: db::raw!("name_i18n || jsonb_build_object({locale}::text, {name}::text)"),
            delivery: &t.delivery,
            active: t.active,
            attendance_states: json_states(&t.attendance_states),
            occurrence_states: json_states(&t.occurrence_states),
            guardian_signature_rule: t.guardian_signature_rule.as_deref().filter(|r| !r.is_empty()),
            deduction_rule_code: t.deduction_rule_code.as_deref().filter(|r| !r.is_empty()),
            suspension_policy: suspension_policy(&t),
            refund_policy: t.refund_policy.clone().filter(|p| !p.is_null()),
            occurrence_policy: occurrence_policy(&t),
        })
        .await
        .map_err(code_taken)?;
    Ok(NoContent)
}

/// Elimina un tipo senza offerte, con i suoi requisiti. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/offer-types/{offer_type}", tag = "structure", params(("offer_type" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"),
              (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`offer_type.in_use`")))]
pub async fn destroy(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<NoContent> {
    current.authorize(OfferTypePolicy::manage, ()).await?;
    let code = removals::code_of("offer_type", id).await?;
    let named = removals::named_in_conditions("person.enrolled_offer_types", Some(&code)).await?;
    removals::refuse_if(named, "offer_type.in_use")?;
    removals::remove("offer_type", id, "offer_type.in_use").await?;
    Ok(NoContent)
}

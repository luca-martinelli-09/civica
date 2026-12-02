//! Tipi di offerta (corso, squadra, turno, gita, tesseramento, evento) con gli stati del registro
//! e delle presenze. Ogni stato dice che effetto ha: una lezione annullata dal maestro genera un
//! recupero, un allenamento saltato per infortunio non conta né come presenza né come assenza.
//! Un tipo senza stati propri eredita quelli predefiniti, con il risolutore dei livelli.

use axum::Json;
use axum::extract::Path;
use axum::http::StatusCode;
use laravel::auth::Authorizable as _;
use laravel::db::{self, values};
use laravel::model::create;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::levels::{self, Level, Origin};
use crate::models::{self, OfferTypePolicy};
const DELIVERIES: [&str; 4] = ["group", "individual", "shifts", "membership"];

#[derive(Serialize, Deserialize, Clone, utoipa::ToSchema)]
pub struct AttendanceState {
    pub code: String,
    pub label: String,
    pub counts_as_present: bool,
    pub counts_as_absence: bool,
}

#[derive(Serialize, Deserialize, Clone, utoipa::ToSchema)]
pub struct OccurrenceState {
    pub code: String,
    pub label: String,
    /// La lezione o l'allenamento conta come svolto (monte ore, compenso del maestro).
    pub counts_as_held: bool,
    /// Dà diritto a un recupero.
    pub generates_recovery: bool,
    /// Conta come assenza di chi partecipa.
    pub counts_as_absence: bool,
}

/// Regola del registro (analisi §15.4.1): il recupero per assenza.
#[derive(Serialize, Deserialize, Clone, utoipa::ToSchema)]
pub struct OccurrencePolicy {
    /// Un'assenza avvisata in tempo dà diritto al recupero.
    #[serde(default)]
    pub absence_recovery: bool,
    /// Ore di preavviso minimo della famiglia.
    #[serde(default = "day")]
    pub notice_hours: i32,
    /// Recuperi per assenza al massimo per periodo; assente = senza limite.
    pub max_per_period: Option<i32>,
    /// Durata del periodo in mesi dall'inizio dell'anno (4 = quadrimestri).
    #[serde(default = "four")]
    pub period_months: i32,
    /// Il recupero va fatto entro la fine del periodo, poi decade.
    #[serde(default = "yes")]
    pub expires_at_period_end: bool,
}

fn day() -> i32 {
    24
}

fn four() -> i32 {
    4
}

impl Default for OccurrencePolicy {
    fn default() -> Self {
        serde_json::from_value(serde_json::json!({})).expect("predefiniti")
    }
}

/// Predefiniti della piattaforma (livello `platform`).
pub(crate) fn default_attendance() -> Vec<AttendanceState> {
    let s = |code: &str, label: &str, present, absence| AttendanceState {
        code: code.into(),
        label: label.into(),
        counts_as_present: present,
        counts_as_absence: absence,
    };
    vec![
        s("present", "Presente", true, false),
        s("absent", "Assente", false, true),
        s("justified", "Assente giustificato", false, false),
        s("late", "In ritardo", true, false),
    ]
}

pub(crate) fn default_occurrence() -> Vec<OccurrenceState> {
    let s = |code: &str, label: &str, held, recovery, absence| OccurrenceState {
        code: code.into(),
        label: label.into(),
        counts_as_held: held,
        generates_recovery: recovery,
        counts_as_absence: absence,
    };
    vec![
        s("held", "Svolta", true, false, false),
        s(
            "cancelled_by_staff",
            "Annullata dall'insegnante",
            false,
            true,
            false,
        ),
        s(
            "cancelled_by_family",
            "Annullata dalla famiglia",
            false,
            false,
            true,
        ),
        s("holiday", "Festività", false, false, false),
    ]
}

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

#[derive(Deserialize, utoipa::ToSchema)]
pub struct OfferTypeInput {
    pub code: String,
    pub name: String,
    pub delivery: String,
    #[serde(default = "yes")]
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

fn yes() -> bool {
    true
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OfferTypeSaved {
    pub id: Uuid,
}

fn platform() -> Origin {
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
        .is_none_or(|p| crate::credit::check_refund_policy(p).is_ok());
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
pub async fn list(current: CurrentAccount) -> Result<Json<Vec<OfferType>>, AppError> {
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
pub async fn create(
    current: CurrentAccount,
    Json(t): Json<OfferTypeInput>,
) -> Result<(StatusCode, Json<OfferTypeSaved>), AppError> {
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
    Ok((StatusCode::CREATED, Json(OfferTypeSaved { id: created.id })))
}

/// Modifica un tipo di offerta; stati assenti = tornano quelli ereditati. Permesso `structure.manage`.
#[utoipa::path(put, path = "/offer-types/{offer_type}", tag = "structure", params(("offer_type" = Uuid, Path)),
    request_body = OfferTypeInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn update(
    current: CurrentAccount,
    Path(id): Path<Uuid>,
    Json(t): Json<OfferTypeInput>,
) -> Result<StatusCode, AppError> {
    let code = check(&t)?;
    current.authorize(OfferTypePolicy::manage, ()).await?;
    let (locale, name) = (&current.tenant.default_locale, t.name.trim());
    // il nome nella lingua si fonde con le altre lingue nella stessa istruzione
    let done = models::OfferType::query()
        .filter(models::OfferType::id.eq(id))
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
    if done == 0 {
        return Err(AppError::NotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct InheritedStates {
    pub attendance: AttendanceSetting,
    pub occurrence: OccurrenceSetting,
}

/// Stati che un tipo eredita se non ne ha di propri, con il livello da cui vengono.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/offer-types/inherited", tag = "structure", security(("session" = [])),
    responses((status = 200, body = InheritedStates)))]
pub async fn inherited(current: CurrentAccount) -> Result<Json<InheritedStates>, AppError> {
    current.authorize(OfferTypePolicy::view_any, ()).await?;
    Ok(Json(InheritedStates {
        attendance: AttendanceSetting {
            states: default_attendance(),
            origin: platform(),
        },
        occurrence: OccurrenceSetting {
            states: default_occurrence(),
            origin: platform(),
        },
    }))
}

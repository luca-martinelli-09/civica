//! Stati del registro e delle presenze dei tipi di offerta, con la regola del recupero per assenza e
//! i predefiniti della piattaforma (usati dal registro e dai recuperi).

use serde::Serialize;

#[laravel::input]
#[derive(Serialize, Clone, utoipa::ToSchema)]
pub struct AttendanceState {
    pub code: String,
    pub label: String,
    pub counts_as_present: bool,
    pub counts_as_absence: bool,
}

#[laravel::input]
#[derive(Serialize, Clone, utoipa::ToSchema)]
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
#[laravel::input]
#[derive(Serialize, Clone, utoipa::ToSchema)]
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
    #[serde(default = "crate::http::handlers::option_lists::yes")]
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

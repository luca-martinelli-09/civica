//! Livelli ed eredità (analisi §17.11): piattaforma → profilo → ente → entità giuridica → unità →
//! tipo di offerta → offerta (e spazio padre → spazio). Vince il livello più specifico che ha un
//! valore; un valore vuoto eredita. Ogni configurazione si imposta solo fra il suo livello minimo
//! e massimo. Un solo risolutore per tutti: nessun modulo scrive la sua cascata.

use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::error::AppError;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Platform,
    Profile,
    Tenant,
    LegalEntity,
    Unit,
    OfferType,
    Offer,
    ParentSpace,
    Space,
}

/// Configurazione con i livelli in cui si può impostare (tabella dell'analisi §17.11).
pub struct Setting {
    pub key: &'static str,
    pub min: Level,
    pub max: Level,
}

pub const SETTINGS: &[Setting] = &[
    Setting {
        key: "integrations",
        min: Level::Platform,
        max: Level::LegalEntity,
    },
    Setting {
        key: "vocabulary",
        min: Level::Tenant,
        max: Level::Unit,
    },
    Setting {
        key: "notifications",
        min: Level::Tenant,
        max: Level::Unit,
    },
    Setting {
        key: "branding",
        min: Level::LegalEntity,
        max: Level::Unit,
    },
    Setting {
        key: "refund_policy",
        min: Level::LegalEntity,
        max: Level::Offer,
    },
    Setting {
        key: "suspension_policy",
        min: Level::LegalEntity,
        max: Level::Offer,
    },
    Setting {
        key: "guardian_signature_rule",
        min: Level::LegalEntity,
        max: Level::Offer,
    },
    Setting {
        key: "occurrence_states",
        min: Level::LegalEntity,
        max: Level::Offer,
    },
    Setting {
        key: "occurrence_policy",
        min: Level::LegalEntity,
        max: Level::Offer,
    },
    Setting {
        key: "attendance_states",
        min: Level::LegalEntity,
        max: Level::Offer,
    },
    Setting {
        key: "dunning_policy",
        min: Level::LegalEntity,
        max: Level::Offer,
    },
    Setting {
        key: "requirements",
        min: Level::OfferType,
        max: Level::Offer,
    },
    Setting {
        key: "booking_rules",
        min: Level::ParentSpace,
        max: Level::Space,
    },
    Setting {
        key: "modules",
        min: Level::Platform,
        max: Level::Unit,
    },
];

/// La configurazione si può impostare a questo livello? Altrimenti non si salva.
pub fn allowed(key: &str, level: Level) -> Result<(), AppError> {
    let setting = SETTINGS
        .iter()
        .find(|s| s.key == key)
        .ok_or_else(|| AppError::Internal(format!("configurazione senza livelli: {key}")))?;
    if (setting.min..=setting.max).contains(&level) {
        Ok(())
    } else {
        Err(AppError::LevelNotAllowed)
    }
}

/// Da dove viene un valore: livello e, se c'è, la riga (entità, unità, offerta…) col suo nome.
#[derive(Serialize, Clone, Debug, PartialEq, utoipa::ToSchema)]
pub struct Origin {
    pub level: Level,
    pub id: Option<Uuid>,
    pub name: String,
}

#[derive(Debug, PartialEq)]
pub struct Resolved {
    pub value: Value,
    /// Assente = nessun livello ha un valore: vale quello predefinito dell'interfaccia.
    pub origin: Option<Origin>,
}

/// Valore valido per un contesto: la catena va dal livello più generale al più specifico, e un
/// valore `null` (o mancante) lascia passare quello del livello sopra.
pub fn resolve(chain: impl IntoIterator<Item = (Origin, Option<Value>)>) -> Resolved {
    chain
        .into_iter()
        .filter_map(|(origin, value)| value.filter(|v| !v.is_null()).map(|v| (origin, v)))
        .last()
        .map_or(
            Resolved {
                value: Value::Null,
                origin: None,
            },
            |(origin, value)| Resolved {
                value,
                origin: Some(origin),
            },
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at(level: Level, name: &str) -> Origin {
        Origin {
            level,
            id: None,
            name: name.into(),
        }
    }

    #[test]
    fn vince_il_piu_specifico_e_vuoto_eredita() {
        let entity = (
            at(Level::LegalEntity, "Banda APS"),
            Some(json!({"days": 14})),
        );
        let offer_type = (at(Level::OfferType, "Corso"), Some(json!({"days": 30})));
        let offer = |v: Option<Value>| (at(Level::Offer, "Chitarra"), v);

        let own = resolve([
            entity.clone(),
            offer_type.clone(),
            offer(Some(json!({"days": 0}))),
        ]);
        assert_eq!(own.value, json!({"days": 0}));
        assert_eq!(own.origin.unwrap().level, Level::Offer);

        // tolta dall'offerta, torna quella del tipo di offerta, e si sa da dove viene
        let removed = resolve([entity.clone(), offer_type, offer(Some(Value::Null))]);
        assert_eq!(removed.value, json!({"days": 30}));
        assert_eq!(removed.origin.unwrap().name, "Corso");

        let only_entity = resolve([entity, (at(Level::OfferType, "Corso"), None), offer(None)]);
        assert_eq!(only_entity.origin.unwrap().level, Level::LegalEntity);
        assert_eq!(resolve([offer(None)]).origin, None);
    }

    #[test]
    fn fuori_dai_livelli_non_si_salva() {
        assert!(allowed("refund_policy", Level::Offer).is_ok());
        assert!(matches!(
            allowed("refund_policy", Level::Tenant),
            Err(AppError::LevelNotAllowed)
        ));
        assert!(matches!(
            allowed("vocabulary", Level::Offer),
            Err(AppError::LevelNotAllowed)
        ));
        assert!(allowed("vocabulary", Level::Unit).is_ok());
    }
}

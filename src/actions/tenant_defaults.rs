//! Le liste predefinite di un ente (canali di contatto, ruoli dello staff, organi e cariche,
//! elenchi dell'inventario, stati delle attività, tipi di pratica, modelli dei documenti): si
//! creano una volta alla nascita dell'ente, non alla prima lettura. Ogni passo lascia com'è ciò
//! che c'è già, quindi si può rilanciare (comando `tenants:defaults` per gli enti esistenti).

use serde_json::json;

use crate::sql::Fetch as _;

use crate::actions::{contacts, document_templates, governance, inventory, staff, tasks};
use crate::error::AppError;

/// I tipi di pratica predefiniti: codice, nome, stati, contributo pubblico.
const PRACTICE_TYPES: &[(&str, &str, &str, &[&str], bool)] = &[
    (
        "service",
        "Servizio a terzi",
        "Service for third parties",
        &["requested", "confirmed", "done", "paid"],
        false,
    ),
    (
        "sponsorship",
        "Sponsorizzazione",
        "Sponsorship",
        &["proposed", "signed", "paid"],
        false,
    ),
    (
        "patronage",
        "Patrocinio",
        "Patronage",
        &["requested", "granted", "denied"],
        false,
    ),
    (
        "public_grant",
        "Contributo pubblico",
        "Public grant",
        &["applied", "granted", "paid", "reported"],
        true,
    ),
];

/// Crea nell'ente corrente le liste che mancano, nella sua lingua.
pub async fn create(locale: &str) -> Result<(), AppError> {
    contacts::ensure_channels(locale).await?;
    staff::ensure_roles(locale).await?;
    governance::ensure_defaults(locale).await?;
    inventory::ensure_lists(locale).await?;
    tasks::ensure_default_statuses().await?;
    practice_types().await?;
    document_templates::ensure_defaults().await
}

async fn practice_types() -> Result<(), AppError> {
    for (code, it, en, states, grant) in PRACTICE_TYPES {
        // SQL: gli stati sono un jsonb, che il query builder non lega
        crate::sql::query(
            "insert into practice_type (code, name_i18n, states, public_grant) values ($1, $2, $3, $4)
             on conflict (tenant_id, code) do nothing",
        )
        .bind(code)
        .bind(json!({"it": it, "en": en}))
        .bind(json!(states))
        .bind(grant)
        .exec()
        .await?;
    }
    Ok(())
}

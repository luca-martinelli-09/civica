//! Chi nella famiglia ha dati da completare: i dati obbligatori della registrazione, i campi
//! personalizzati obbligatori che la famiglia compila e i consensi obbligatori non dati. Solo per le
//! persone di cui chi accede può cambiare i dati.

use laravel::http::Json;
use laravel::prelude::Inject;
use serde::Serialize;
use uuid::Uuid;

use crate::AppState;
use crate::actions::custom_fields::{FieldDef, PortalAccess, PrivacyClass, special_values};
use crate::actions::family_signups::{has_field, is_empty};
use crate::actions::portal::{PortalPerson, family};
use crate::actions::signatures::signing_guardians;
use crate::actions::signup_flow::{Catalog, SignupField, SignupItem, current as current_flow};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::http::handlers::person_consents::consents_of;
use crate::models::Person;

#[derive(Serialize, utoipa::ToSchema)]
pub struct ProfileGaps {
    pub person_id: Uuid,
    pub first_name: String,
    /// Dati anagrafici vuoti fra quelli obbligatori nella registrazione; dei figli non si chiedono
    /// email e telefono.
    pub fields: Vec<SignupField>,
    /// I nomi dei campi personalizzati obbligatori vuoti.
    pub custom: Vec<String>,
    /// I titoli delle informative obbligatorie senza un consenso, se chi accede lo può dare.
    pub consents: Vec<String>,
}

/// Le persone della famiglia con dati da completare, chi accede per primo. Basta l'accesso.
#[utoipa::path(get, path = "/portal/profile-gaps", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<ProfileGaps>)))]
pub async fn index(
    state: Inject<AppState>,
    current: CurrentAccount,
) -> laravel::Result<Json<Vec<ProfileGaps>>> {
    let (tenant, locale) = (current.tenant.id, &current.tenant.default_locale);
    let catalog = Catalog::load(locale).await?;
    let (flow, _) = current_flow(tenant, locale, &catalog).await?;
    let wanted: Vec<SignupField> = flow
        .steps
        .iter()
        .flat_map(|s| &s.items)
        .filter_map(|i| match i {
            SignupItem::Field {
                field,
                required: true,
            } => Some(*field),
            _ => None,
        })
        .collect();
    let custom: Vec<&FieldDef> = catalog
        .fields
        .iter()
        .map(|(_, f)| f)
        .filter(|f| f.required && f.portal == PortalAccess::Edit)
        .collect();
    let mut out = vec![];
    for p in family(current.person_id).await? {
        let ward = p.relation == "ward";
        if ward && !p.can_enroll {
            continue;
        }
        let card = Person::find_or_fail(p.id).await?;
        let gaps = ProfileGaps {
            person_id: p.id,
            fields: wanted
                .iter()
                .copied()
                .filter(|f| !(ward && matches!(f, SignupField::Email | SignupField::Phone)))
                .filter(|f| !has_field(&card, *f))
                .collect(),
            custom: empty_custom(&state, tenant, &card, &custom).await?,
            consents: missing_consents(&current, &p).await?,
            first_name: p.first_name,
        };
        if !(gaps.fields.is_empty() && gaps.custom.is_empty() && gaps.consents.is_empty()) {
            out.push(gaps);
        }
    }
    Ok(Json(out))
}

/// Dei dati particolari conta solo se ci sono: il valore non esce da qui.
async fn empty_custom(
    state: &AppState,
    tenant: Uuid,
    card: &Person,
    wanted: &[&FieldDef],
) -> Result<Vec<String>, AppError> {
    let is_special = |f: &FieldDef| f.privacy_class == PrivacyClass::Special;
    let special = if wanted.iter().any(|f| is_special(f)) {
        special_values(state, tenant, card).await?
    } else {
        Default::default()
    };
    Ok(wanted
        .iter()
        .filter(|f| {
            let value = if is_special(f) {
                special.get(&f.key)
            } else {
                card.custom.get(&f.key)
            };
            value.is_none_or(is_empty)
        })
        .map(|f| f.label.clone())
        .collect())
}

async fn missing_consents(
    current: &CurrentAccount,
    p: &PortalPerson,
) -> Result<Vec<String>, AppError> {
    let ward = p.relation == "ward";
    if ward && !signing_guardians(p.id).await?.contains(&current.person_id) {
        return Ok(vec![]);
    }
    Ok(consents_of(p.id, &current.tenant.default_locale)
        .await?
        .into_iter()
        .filter(|c| c.required && matches!(c.status.as_str(), "missing" | "revoked" | "denied"))
        .filter(|c| ward || c.subject_decides)
        .map(|c| c.title)
        .collect())
}

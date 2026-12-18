//! L'impostazione della registrazione delle famiglie dal portale: accesa o spenta, e ciò che serve
//! per comporne il flusso.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use serde::Serialize;

use crate::actions::custom_fields::FieldType;
use crate::actions::signup_flow::{Catalog, Form, SignupField, SignupFlow, current_of};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::portal_custom_values::{PortalField, options};
use crate::permissions::STRUCTURE_MANAGE;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct FamilySignupSetting {
    pub enabled: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct FamilySignupSettings {
    pub enabled: bool,
    /// Il flusso dell'ente, o quello predefinito.
    pub flow: SignupFlow,
    /// Il flusso è dell'ente; falso = predefinito.
    pub customized: bool,
    /// I dati che non si tolgono e restano obbligatori.
    pub essential: Vec<SignupField>,
    /// I campi personalizzati attivi da aggiungere al flusso: delle persone e, nella domanda, del
    /// socio (senza dati particolari).
    pub custom_fields: Vec<SignupCustomField>,
    /// I tipi di consenso non archiviati, da aggiungere al flusso.
    pub consent_kinds: Vec<SignupConsentKind>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SignupCustomField {
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub field_type: FieldType,
    pub required: bool,
    /// Il nome del gruppo.
    pub group: String,
    /// Il campo con le sue voci, per scegliere un valore fisso.
    pub definition: PortalField,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SignupConsentKind {
    pub code: String,
    /// Assente per un tipo di sempre non rinominato: si usa la traduzione.
    pub name: Option<String>,
    pub required: bool,
    /// C'è almeno un'informativa in vigore: senza, il consenso non compare.
    pub in_force: bool,
}

/// La registrazione delle famiglie: se è accesa, il flusso e le voci che si possono aggiungere.
/// Permesso `structure.manage`.
#[utoipa::path(get, path = "/tenant/family-signup", tag = "portal", security(("session" = [])),
    responses((status = 200, body = FamilySignupSettings), (status = 403, body = ErrorBody)))]
pub async fn show(current_account: CurrentAccount) -> laravel::Result<Json<FamilySignupSettings>> {
    current_account.require(STRUCTURE_MANAGE).await?;
    Ok(Json(settings(&current_account, Form::Signup).await?))
}

/// Il flusso di un modulo con ciò che ci si può aggiungere.
pub(crate) async fn settings(
    current_account: &CurrentAccount,
    form: Form,
) -> laravel::Result<FamilySignupSettings> {
    let tenant = &current_account.tenant;
    let catalog = Catalog::load_for(&tenant.default_locale, form).await?;
    let options = options(&tenant.default_locale).await?;
    let (flow, customized) = current_of(form, tenant.id, &tenant.default_locale, &catalog).await?;
    let consent_kinds = catalog
        .kinds
        .iter()
        .map(|k| SignupConsentKind {
            code: k.code.clone(),
            name: k.name.clone(),
            required: k.required,
            in_force: catalog.notices_of(&k.code).next().is_some(),
        })
        .collect();
    Ok(FamilySignupSettings {
        enabled: tenant.family_signup,
        flow,
        customized,
        essential: match form {
            Form::Signup => SignupField::ESSENTIAL.into(),
            Form::Application => vec![],
        },
        consent_kinds,
        custom_fields: catalog
            .fields
            .into_iter()
            .map(|(group, f)| SignupCustomField {
                definition: PortalField::new(&f, &options),
                key: f.key,
                label: f.label,
                field_type: f.field_type,
                required: f.required,
                group,
            })
            .collect(),
    })
}

/// Accende o spegne la registrazione delle famiglie dal portale. Permesso `structure.manage`.
#[utoipa::path(put, path = "/tenant/family-signup", tag = "portal", request_body = FamilySignupSetting,
    security(("session" = [])), responses((status = 204), (status = 403, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Valid(s): Valid<FamilySignupSetting>,
) -> laravel::Result<NoContent> {
    current.require(STRUCTURE_MANAGE).await?;
    crate::actions::data::family_signups::set_enabled(current.tenant.id, s.enabled).await?;
    Ok(NoContent)
}

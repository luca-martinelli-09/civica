//! La registrazione delle famiglie dal portale: se l'ente lo consente, chi non ha un account si
//! registra da solo e riceve il link per scegliere la password, lo stesso degli inviti, che prova
//! anche che l'email è sua. Oltre a nome, cognome ed email i dati sono quelli del flusso dell'ente
//! (`actions::signup_flow`) e si scrivono sulla scheda solo con quel link (`actions::family_signups`).

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::{Json, NoContent};
use laravel::prelude::Inject;
use serde::Serialize;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::AppState;
use crate::actions::accounts::{account_of, invite_person, remind};
use crate::actions::custom_fields::list_items;
use crate::actions::families::{adult, email_is, person_for};
use crate::actions::family_signups::{Signup, check, keep};
use crate::actions::persons::PersonInput;
use crate::actions::signup_flow::{
    Catalog, SignupField, SignupFlow, SignupItem, SignupNotice, current, public,
};
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::portal_custom_values::{PortalField, options};
use crate::models::{Account, Person, Sex};
use crate::tenancy::Tenant;
use crate::tenancy::origin;

/// Ciò che chi si registra vede, step per step.
#[derive(Serialize, utoipa::ToSchema)]
pub struct PublicSignup {
    pub steps: Vec<PublicSignupStep>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PublicSignupStep {
    pub id: String,
    pub title: String,
    pub text: Option<String>,
    pub items: Vec<PublicSignupItem>,
}

#[derive(Serialize, utoipa::ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PublicSignupItem {
    Field {
        field: SignupField,
        required: bool,
    },
    Custom {
        /// Il campo con le voci da scegliere; `required` è quello del flusso.
        definition: PortalField,
    },
    Consent {
        kind: String,
        required: bool,
        /// Le informative in vigore, una per entità: ognuna si accetta a parte.
        notices: Vec<SignupNotice>,
    },
    Text {
        title: Option<String>,
        body: String,
    },
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct FamilySignup {
    #[validate(required.message("person.name_required"))]
    pub first_name: String,
    #[validate(required.message("person.name_required"))]
    pub last_name: String,
    pub email: String,
    /// Con o senza prefisso internazionale: senza, si intende italiano.
    pub phone: Option<String>,
    pub sex: Option<Sex>,
    #[schema(value_type = Option<NaiveDate>)]
    pub birth_date: Option<laravel::time::civil::Date>,
    pub birth_place: Option<String>,
    /// Codici ISO 3166 a due lettere.
    pub birth_country: Option<String>,
    pub tax_code: Option<String>,
    pub citizenship: Option<String>,
    pub street: Option<String>,
    pub postal_code: Option<String>,
    pub city: Option<String>,
    pub province: Option<String>,
    pub country: Option<String>,
    /// I campi personalizzati del flusso, per chiave.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub custom: Map<String, Value>,
    /// Le informative accettate.
    #[serde(default)]
    pub consents: Vec<Uuid>,
}

impl From<FamilySignup> for Signup {
    fn from(r: FamilySignup) -> Self {
        Self {
            person: PersonInput {
                first_name: r.first_name,
                last_name: r.last_name,
                email: Some(r.email),
                phone: r.phone,
                sex: r.sex,
                birth_date: r.birth_date,
                birth_place: r.birth_place,
                birth_country: r.birth_country,
                tax_code: r.tax_code,
                citizenship: r.citizenship,
                street: r.street,
                postal_code: r.postal_code,
                city: r.city,
                province: r.province,
                country: r.country,
                preferred_locale: None,
            },
            custom: r.custom,
            consents: r.consents,
        }
    }
}

/// L'ente accetta le registrazioni? Senza, queste rotte non ci sono.
pub(crate) fn open(tenant: &Tenant) -> Result<(), AppError> {
    if tenant.family_signup {
        Ok(())
    } else {
        Err(AppError::NotFound)
    }
}

/// Il flusso da mostrare e ciò che contiene.
async fn visible(tenant: &Tenant) -> Result<(SignupFlow, Catalog), AppError> {
    let catalog = Catalog::load(&tenant.default_locale).await?;
    let (flow, _) = current(tenant.id, &tenant.default_locale, &catalog).await?;
    Ok((public(flow, &catalog), catalog))
}

/// Gli step della registrazione di una famiglia, senza accesso. 404 se l'ente non la consente.
#[utoipa::path(get, path = "/public/family-signup", tag = "portal",
    responses((status = 200, body = PublicSignup),
              (status = 404, body = ErrorBody, description = "`not_found`: l'ente non accetta registrazioni")))]
pub async fn show(tenant: Tenant) -> laravel::Result<Json<PublicSignup>> {
    open(&tenant)?;
    let (flow, catalog) = visible(&tenant).await?;
    let options = options(&tenant.default_locale).await?;
    let item = |item: SignupItem| {
        Some(match item {
            SignupItem::Field { field, required } => PublicSignupItem::Field { field, required },
            SignupItem::Text { title, body } => PublicSignupItem::Text { title, body },
            SignupItem::Consent { kind, required } => PublicSignupItem::Consent {
                notices: catalog.notices_of(&kind).cloned().collect(),
                kind,
                required,
            },
            SignupItem::Custom { key, required } => {
                let f = catalog.field(&key)?;
                PublicSignupItem::Custom {
                    definition: PortalField {
                        id: f.id,
                        key,
                        label: f.label.clone(),
                        help: f.help.clone(),
                        field_type: f.field_type,
                        option_list_id: f.option_list_id,
                        required,
                        options: f
                            .option_list_id
                            .and_then(|l| options.get(&l).cloned())
                            .unwrap_or_default(),
                        editable: true,
                    },
                }
            }
        })
    };
    Ok(Json(PublicSignup {
        steps: flow
            .steps
            .into_iter()
            .map(|s| PublicSignupStep {
                id: s.id,
                title: s.title,
                text: s.text,
                items: s.items.into_iter().filter_map(item).collect(),
            })
            .collect(),
    }))
}

/// Registrazione di una famiglia, senza accesso: arriva per email il link per scegliere la password
/// (o, a chi ha già un account, un link di accesso). I dati oltre a nome, cognome ed email si
/// scrivono sulla scheda quando si sceglie la password. Risponde sempre 204, così non rivela chi ha
/// già un account. 404 se l'ente non la consente.
#[utoipa::path(post, path = "/public/family-signup", tag = "portal", request_body = FamilySignup,
    responses((status = 204), (status = 400, body = ErrorBody, description = "`person.name_required`, `person.email_invalid`, `person.phone_invalid`, `person.country_invalid`, `person.tax_code_invalid`, `person.tax_code_mismatch`; con i campi in `fields` (`custom.<chiave>`, `consents.<informativa>`): `family_signup.required_missing`, `family_signup.consent_required`, `family_signup.adult_only`, `family_signup.field_unexpected`, `custom.value_invalid`"),
              (status = 404, body = ErrorBody, description = "`not_found`: l'ente non accetta registrazioni")))]
pub async fn store(
    state: Inject<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    Valid(r): Valid<FamilySignup>,
) -> laravel::Result<NoContent> {
    open(&tenant)?;
    let input = adult(r.first_name.clone(), r.last_name.clone(), r.email.clone())?;
    let (flow, catalog) = visible(&tenant).await?;
    let signup = check(
        r.into(),
        &flow,
        &catalog,
        &list_items().await?,
        crate::tenancy::today().await?,
    )?;
    let email = input.email.clone().unwrap_or_default();
    let origin = origin(&headers, state.secure_cookies);
    let account = Account::query().filter(email_is(&email)).first().await?;
    let person = match account {
        Some(a) if a.status == "active" => {
            remind(&tenant, a.id, &origin).await?;
            return Ok(NoContent);
        }
        // account sospeso o chiuso: decide la segreteria
        Some(a) if a.status != "invited" => return Ok(NoContent),
        Some(a) => a.person_id,
        None => person_for(input, signup.person.tax_code.as_deref()).await?,
    };
    if may_keep(person, &signup.person).await? {
        keep(&state, tenant.id, person, &signup).await?;
    }
    invite_person(&tenant, person, &email, &origin).await?;
    Ok(NoContent)
}

/// I dati si tengono per chi non è ancora entrato ed è quella persona, per codice fiscale o, se uno
/// dei due manca, per nome e cognome: con un'email di famiglia l'invito in attesa può essere di un
/// altro, e i dati non sono i suoi.
async fn may_keep(person: Uuid, sent: &PersonInput) -> laravel::Result<bool> {
    let waiting = account_of(person)
        .await?
        .is_none_or(|a| a.status == "invited");
    let p = Person::find_or_fail(person).await?;
    let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
    let is_them = match (&p.tax_code, &sent.tax_code) {
        (Some(known), Some(sent)) => known == sent,
        _ => same(&p.first_name, &sent.first_name) && same(&p.last_name, &sent.last_name),
    };
    Ok(waiting && is_them)
}

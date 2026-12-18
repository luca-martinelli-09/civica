//! Il flusso della registrazione delle famiglie: gli step con le loro voci (dati anagrafici, campi
//! personalizzati, consensi, testi), quello predefinito e i controlli di quello scelto dall'ente.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::actions::consent_kinds::ConsentKind;
use crate::actions::custom_fields::{FieldDef, FieldType, PortalAccess, PrivacyClass, check_value};
use crate::actions::data::family_signups as data;
use crate::error::AppError;
use crate::i18n::t;

const MAX_STEPS: usize = 8;
const MAX_ITEMS: usize = 30;
const MAX_TITLE: usize = 80;
const MAX_TEXT: usize = 4000;

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SignupFlow {
    pub steps: Vec<SignupStep>,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
pub struct SignupStep {
    /// Lo sceglie il client: riconosce lo step quando si riordina.
    pub id: String,
    pub title: String,
    /// Testo semplice, con gli a capo.
    #[serde(default)]
    pub text: Option<String>,
    pub items: Vec<SignupItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SignupItem {
    /// Un dato anagrafico.
    Field {
        field: SignupField,
        #[serde(default)]
        required: bool,
    },
    /// Un campo personalizzato delle persone.
    Custom {
        key: String,
        #[serde(default)]
        required: bool,
        /// Valore fisso: il campo non si mostra e chi si registra lo riceve sempre così (es. il
        /// canale della domanda «online»). In un campo data `"@today"` è il giorno dell'invio.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<Value>,
    },
    /// Le informative in vigore di un tipo di consenso.
    Consent {
        kind: String,
        #[serde(default)]
        required: bool,
    },
    /// Un testo informativo, semplice, con gli a capo.
    Text {
        #[serde(default)]
        title: Option<String>,
        body: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SignupField {
    FirstName,
    LastName,
    Email,
    Phone,
    Sex,
    BirthDate,
    BirthPlace,
    BirthCountry,
    TaxCode,
    Citizenship,
    /// Via, CAP, comune, provincia e paese.
    Address,
}

impl SignupField {
    /// Nome, cognome ed email: sempre nel flusso e sempre obbligatori.
    pub const ESSENTIAL: [Self; 3] = [Self::FirstName, Self::LastName, Self::Email];
}

/// Ciò che l'ente può mettere nel flusso.
pub struct Catalog {
    /// I campi personalizzati attivi delle persone, col nome del gruppo.
    pub fields: Vec<(String, FieldDef)>,
    /// I tipi di consenso non archiviati.
    pub kinds: Vec<ConsentKind>,
    /// Le informative in vigore, una per entità e tipo.
    pub notices: Vec<SignupNotice>,
    /// Le voci attive di ogni elenco, per controllare i valori fissi.
    pub lists: HashMap<Uuid, Vec<String>>,
    /// Le chiavi dei campi del socio, nel modulo della domanda: si salvano sulla domanda.
    pub membership: HashSet<String>,
}

/// Quale modulo: la registrazione delle famiglie o la domanda di ammissione dall'area personale.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Signup,
    Application,
}

#[derive(Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct SignupNotice {
    pub id: Uuid,
    #[serde(skip)]
    pub kind: String,
    pub title: String,
    /// In HTML sicuro.
    #[serde(serialize_with = "crate::rich_text::serialize")]
    pub body: String,
    pub version: String,
    pub entity_name: String,
}

impl Catalog {
    pub async fn load(locale: &str) -> Result<Self, AppError> {
        Self::load_for(locale, Form::Signup).await
    }

    /// Per la domanda anche i campi del socio; niente dati particolari, che la domanda non cifra.
    // shortcut: i campi `special` non si possono mettere nella domanda, se servono vanno cifrati
    pub async fn load_for(locale: &str, form: Form) -> Result<Self, AppError> {
        let fields_of = async |entity: &str| -> Result<Vec<(String, FieldDef)>, AppError> {
            let defs = crate::actions::custom_fields::defs_of(locale, entity).await?;
            let groups = crate::actions::data::custom_fields::groups(locale, entity).await?;
            Ok(groups
                .into_iter()
                .flat_map(|(id, _, _, name, _)| {
                    defs.iter()
                        .filter(move |f| f.active && f.group_id == id)
                        .map(move |f| (name.clone(), f.clone()))
                })
                .collect())
        };
        let mut fields = fields_of("person").await?;
        let mut membership = HashSet::new();
        if form == Form::Application {
            let of_member = fields_of("membership").await?;
            membership = of_member.iter().map(|(_, f)| f.key.clone()).collect();
            fields.extend(of_member);
            fields.retain(|(_, f)| f.privacy_class != PrivacyClass::Special);
        }
        Ok(Self {
            fields,
            kinds: crate::actions::consent_kinds::all(locale)
                .await?
                .into_iter()
                .filter(|k| !k.archived)
                .collect(),
            notices: data::notices(locale).await?,
            lists: crate::actions::custom_fields::list_items().await?,
            membership,
        })
    }

    pub fn field(&self, key: &str) -> Option<&FieldDef> {
        self.fields.iter().map(|(_, f)| f).find(|f| f.key == key)
    }

    pub fn notices_of(&self, kind: &str) -> impl Iterator<Item = &SignupNotice> {
        self.notices.iter().filter(move |n| n.kind == kind)
    }

    fn has_kind(&self, kind: &str) -> bool {
        self.kinds.iter().any(|k| k.code == kind)
    }
}

/// Il flusso finché l'ente non ne sceglie uno.
pub fn default_flow(locale: &str, catalog: &Catalog) -> SignupFlow {
    use SignupField as F;
    let step = |id: &str, items: Vec<SignupItem>| SignupStep {
        id: id.into(),
        title: t(locale, &format!("family-signup-step-{id}"), &[]),
        text: None,
        items,
    };
    let field = |required: bool| move |field: F| SignupItem::Field { field, required };
    // solo quelli che l'ente fa già compilare dal portale: gli altri sono interni, e qui li leggerebbe
    // chiunque. Chi compone il flusso può aggiungerli
    let custom = catalog
        .fields
        .iter()
        .filter(|(_, f)| f.required && f.portal == PortalAccess::Edit);
    let consents = catalog.kinds.iter().filter(|k| k.required);
    SignupFlow {
        steps: vec![
            step(
                "who",
                [F::FirstName, F::LastName, F::TaxCode, F::Email]
                    .map(field(true))
                    .into(),
            ),
            step(
                "data",
                [
                    F::Sex,
                    F::BirthDate,
                    F::BirthPlace,
                    F::BirthCountry,
                    F::Phone,
                ]
                .map(field(false))
                .into_iter()
                .chain(custom.map(|(_, f)| SignupItem::Custom {
                    key: f.key.clone(),
                    required: true,
                    value: None,
                }))
                .collect(),
            ),
            step(
                "consents",
                consents
                    .map(|k| SignupItem::Consent {
                        kind: k.code.clone(),
                        required: true,
                    })
                    .collect(),
            ),
        ],
    }
}

/// La domanda predefinita: i dati del libro soci e i consensi obbligatori.
pub fn default_application(locale: &str, catalog: &Catalog) -> SignupFlow {
    use SignupField as F;
    let field = |required: bool| move |field: F| SignupItem::Field { field, required };
    let step = |id: &str, items: Vec<SignupItem>| SignupStep {
        id: id.into(),
        title: t(locale, &format!("membership-application-step-{id}"), &[]),
        text: None,
        items,
    };
    SignupFlow {
        steps: vec![
            step(
                "data",
                [F::FirstName, F::LastName, F::TaxCode, F::Address]
                    .map(field(true))
                    .into_iter()
                    .chain([F::BirthDate, F::BirthPlace, F::Email, F::Phone].map(field(false)))
                    .collect(),
            ),
            step(
                "consents",
                catalog
                    .kinds
                    .iter()
                    .filter(|k| k.required)
                    .map(|k| SignupItem::Consent {
                        kind: k.code.clone(),
                        required: true,
                    })
                    .collect(),
            ),
        ],
    }
}

/// Il flusso dell'ente, o quello predefinito, e se è quello dell'ente. I campi spenti e i tipi
/// archiviati dopo il salvataggio non ci sono più.
pub async fn current(
    tenant: Uuid,
    locale: &str,
    catalog: &Catalog,
) -> Result<(SignupFlow, bool), AppError> {
    current_of(Form::Signup, tenant, locale, catalog).await
}

pub async fn current_of(
    form: Form,
    tenant: Uuid,
    locale: &str,
    catalog: &Catalog,
) -> Result<(SignupFlow, bool), AppError> {
    let saved = match form {
        Form::Signup => data::flow(tenant).await?,
        Form::Application => data::application_flow(tenant).await?,
    };
    let Some(saved) = saved else {
        let flow = match form {
            Form::Signup => default_flow(locale, catalog),
            Form::Application => default_application(locale, catalog),
        };
        return Ok((filtered(flow, |_| true), false));
    };
    let flow: SignupFlow =
        serde_json::from_value(saved).map_err(|e| AppError::Internal(e.to_string()))?;
    let alive = |item: &SignupItem| match item {
        SignupItem::Custom { key, .. } => catalog.field(key).is_some(),
        SignupItem::Consent { kind, .. } => catalog.has_kind(kind),
        _ => true,
    };
    Ok((filtered(flow, alive), true))
}

/// Il valore fisso di un campo data che vale il giorno dell'invio.
pub const TODAY: &str = "@today";

/// I campi con un valore fisso, che chi si registra non vede e riceve così; `"@today"` diventa
/// `today`, il giorno dell'invio.
pub fn fixed(flow: &SignupFlow, today: chrono::NaiveDate) -> Vec<(String, Value)> {
    flow.steps
        .iter()
        .flat_map(|s| &s.items)
        .filter_map(|item| match item {
            SignupItem::Custom {
                key,
                value: Some(v),
                ..
            } if v.as_str() == Some(TODAY) => Some((key.clone(), Value::String(today.to_string()))),
            SignupItem::Custom {
                key,
                value: Some(v),
                ..
            } => Some((key.clone(), v.clone())),
            _ => None,
        })
        .collect()
}

/// Il flusso come lo vede chi si registra: senza i campi con un valore fisso, i consensi che non
/// hanno un'informativa in vigore e gli step rimasti vuoti; un consenso obbligatorio per l'ente lo
/// è anche qui.
pub fn public(flow: SignupFlow, catalog: &Catalog) -> SignupFlow {
    let flow = filtered(flow, |item| match item {
        SignupItem::Consent { kind, .. } => catalog.notices_of(kind).next().is_some(),
        SignupItem::Custom { value, .. } => value.is_none(),
        _ => true,
    });
    let strict = |item| match item {
        SignupItem::Consent { kind, required } => SignupItem::Consent {
            required: required || catalog.kinds.iter().any(|k| k.code == kind && k.required),
            kind,
        },
        other => other,
    };
    SignupFlow {
        steps: flow
            .steps
            .into_iter()
            .filter(|s| !s.items.is_empty())
            .map(|s| SignupStep {
                items: s.items.into_iter().map(strict).collect(),
                ..s
            })
            .collect(),
    }
}

fn filtered(flow: SignupFlow, keep: impl Fn(&SignupItem) -> bool) -> SignupFlow {
    SignupFlow {
        steps: flow
            .steps
            .into_iter()
            .map(|s| SignupStep {
                items: s.items.into_iter().filter(&keep).collect(),
                ..s
            })
            .collect(),
    }
}

/// Il flusso inviato dall'editor, controllato e ripulito; nella registrazione nome, cognome ed
/// email ci sono sempre, nella domanda si prendono dalla scheda se mancano.
pub fn check(sent: Value, catalog: &Catalog, form: Form) -> Result<SignupFlow, AppError> {
    let invalid = |why: String| AppError::SignupFlowInvalid(why);
    let flow: SignupFlow = serde_json::from_value(sent).map_err(|e| invalid(e.to_string()))?;
    if !(1..=MAX_STEPS).contains(&flow.steps.len()) {
        return Err(invalid(format!("da 1 a {MAX_STEPS} step")));
    }
    let essential: &[SignupField] = match form {
        Form::Signup => &SignupField::ESSENTIAL,
        Form::Application => &[],
    };
    let steps = flow
        .steps
        .into_iter()
        .map(|s| check_step(s, catalog, essential))
        .collect::<Result<Vec<_>, _>>()?;
    let mut ids = HashSet::new();
    if let Some(s) = steps.iter().find(|s| !ids.insert(s.id.as_str())) {
        return Err(invalid(format!("due step con lo stesso id «{}»", s.id)));
    }
    let mut seen = HashSet::new();
    let doubled = steps
        .iter()
        .flat_map(|s| &s.items)
        .filter_map(name_of)
        .find(|n| !seen.insert(n.clone()));
    if let Some(name) = doubled {
        return Err(invalid(format!("«{name}» c'è due volte")));
    }
    for &essential in essential {
        let there = steps.iter().flat_map(|s| &s.items).any(
            |i| matches!(i, SignupItem::Field { field, required: true } if *field == essential),
        );
        if !there {
            return Err(invalid(format!("manca «{}»", code(essential))));
        }
    }
    Ok(SignupFlow { steps })
}

fn check_step(
    step: SignupStep,
    catalog: &Catalog,
    essential: &[SignupField],
) -> Result<SignupStep, AppError> {
    let invalid = |why: String| AppError::SignupFlowInvalid(why);
    let title = step.title.trim().to_owned();
    let long = |s: &str, max: usize| s.chars().count() > max;
    if title.is_empty() || long(&title, MAX_TITLE) {
        return Err(invalid(format!(
            "il titolo di ogni step, al massimo {MAX_TITLE} caratteri"
        )));
    }
    if step.id.is_empty() || long(&step.id, 40) {
        return Err(invalid(format!("«{title}»: id dello step")));
    }
    if !(1..=MAX_ITEMS).contains(&step.items.len()) {
        return Err(invalid(format!("«{title}»: da 1 a {MAX_ITEMS} voci")));
    }
    let text = clean(step.text);
    if text.as_deref().is_some_and(|s| long(s, MAX_TEXT)) {
        return Err(invalid(format!(
            "«{title}»: testo oltre {MAX_TEXT} caratteri"
        )));
    }
    let items = step
        .items
        .into_iter()
        .map(|item| match item {
            SignupItem::Field { field, required } => Ok(SignupItem::Field {
                field,
                required: required || essential.contains(&field),
            }),
            SignupItem::Custom { ref key, .. } if catalog.field(key).is_none() => {
                Err(invalid(format!("campo «{key}» inesistente o spento")))
            }
            // un valore fisso vuoto è come nessun valore; uno pieno deve andar bene al campo
            SignupItem::Custom {
                key,
                required,
                value: Some(v),
            } => match v {
                Value::Null => Ok(SignupItem::Custom {
                    key,
                    required,
                    value: None,
                }),
                Value::String(s) if s.trim().is_empty() => Ok(SignupItem::Custom {
                    key,
                    required,
                    value: None,
                }),
                Value::Array(a) if a.is_empty() => Ok(SignupItem::Custom {
                    key,
                    required,
                    value: None,
                }),
                v => match catalog.field(&key) {
                    Some(f)
                        if check_value(f, &v, &catalog.lists)
                            || (f.field_type == FieldType::Date && v.as_str() == Some(TODAY)) =>
                    {
                        Ok(SignupItem::Custom {
                            key,
                            required: false,
                            value: Some(v),
                        })
                    }
                    _ => Err(invalid(format!("valore fisso di «{key}» non valido"))),
                },
            },
            SignupItem::Consent { ref kind, .. } if !catalog.has_kind(kind) => Err(invalid(
                format!("tipo di consenso «{kind}» inesistente o archiviato"),
            )),
            SignupItem::Text { title: t, body } => {
                let (t, body) = (clean(t), body.trim().to_owned());
                if body.is_empty() || long(&body, MAX_TEXT) {
                    Err(invalid(format!(
                        "«{title}»: un testo informativo vuoto o oltre {MAX_TEXT} caratteri"
                    )))
                } else if t.as_deref().is_some_and(|t| long(t, MAX_TITLE)) {
                    Err(invalid(format!(
                        "«{title}»: titolo di un testo oltre {MAX_TITLE} caratteri"
                    )))
                } else {
                    Ok(SignupItem::Text { title: t, body })
                }
            }
            item => Ok(item),
        })
        .collect::<Result<_, _>>()?;
    Ok(SignupStep {
        id: step.id,
        title,
        text,
        items,
    })
}

fn clean(text: Option<String>) -> Option<String> {
    text.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

/// Il nome del dato anagrafico nel contratto (`first_name`).
fn code(field: SignupField) -> String {
    match serde_json::to_value(field) {
        Ok(Value::String(name)) => name,
        _ => String::new(),
    }
}

/// Ciò che può stare nel flusso una volta sola; i testi no.
fn name_of(item: &SignupItem) -> Option<String> {
    match item {
        SignupItem::Field { field, .. } => Some(code(*field)),
        SignupItem::Custom { key, .. } => Some(format!("custom.{key}")),
        SignupItem::Consent { kind, .. } => Some(format!("consent.{kind}")),
        SignupItem::Text { .. } => None,
    }
}

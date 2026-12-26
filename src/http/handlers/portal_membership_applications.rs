//! La domanda di ammissione dall'area personale, per sé o per un figlio che si può iscrivere: la
//! segreteria la trova fra le domande da decidere, col canale `online`.

use std::collections::HashSet;

use crate::http::Valid;
use crate::sql::Fetch;
use chrono::{DateTime, NaiveDate, Utc};
use laravel::http::{Created, Json};
use laravel::model::update;
use laravel::prelude::Inject;
use serde::Serialize;
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::AppState;
use crate::actions::consents::{ConsentInput, record_act};
use crate::actions::custom_fields::write;
use crate::actions::family_signups::{Signup, check_items, check_texts, granted, inputs, is_empty};
use crate::actions::persons::{PersonInput, tax_code_taken, validate};
use crate::actions::signup_flow::{
    Catalog, Form, SignupFlow, SignupItem, current_of, fixed, public,
};
use crate::http::handlers::family_signups::{PublicSignupStep, public_steps};
use crate::http::handlers::portal_custom_values::options;
use crate::models::{Person, Sex};

use crate::actions::data::membership_types::{MembershipType, list};
use crate::actions::enrollments::SignatureInput;
use crate::actions::membership_applications::{NewApplication, submit};
use crate::actions::memberships::Admittee;
use crate::actions::portal::{family, visible};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::memberships::Saved;

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalMembershipApplications {
    /// I tipi di tessera attivi, con le categorie da scegliere.
    pub types: Vec<MembershipType>,
    /// Le persone della famiglia per cui si può chiedere, con lo stato di oggi.
    pub people: Vec<PortalApplicant>,
    /// Gli step del modulo scelto dall'ente, dopo tessera e categoria.
    pub steps: Vec<PublicSignupStep>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PortalApplicant {
    pub person_id: Uuid,
    /// I dati della scheda, per compilare il modulo: cambiati, si salvano sulla scheda.
    #[sqlx(skip)]
    pub values: ApplicantValues,
    /// Le entità di cui è già socio.
    #[sqlx(json)]
    pub member_of: Vec<Uuid>,
    /// Le domande in attesa: entità e data.
    #[sqlx(json)]
    #[schema(value_type = Vec<PortalPendingApplication>)]
    pub pending: Vec<PortalPendingApplication>,
}

#[derive(Default, Serialize, utoipa::ToSchema)]
pub struct ApplicantValues {
    pub first_name: String,
    pub last_name: String,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub sex: Option<Sex>,
    pub birth_date: Option<NaiveDate>,
    pub birth_place: Option<String>,
    pub birth_country: Option<String>,
    pub tax_code: Option<String>,
    pub citizenship: Option<String>,
    pub street: Option<String>,
    pub postal_code: Option<String>,
    pub city: Option<String>,
    pub province: Option<String>,
    pub country: String,
    /// I campi personalizzati della persona che il modulo chiede, per chiave.
    #[schema(value_type = Object)]
    pub custom: Map<String, Value>,
}

#[derive(Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct PortalPendingApplication {
    pub legal_entity_id: Uuid,
    pub submitted_at: DateTime<Utc>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PortalMembershipApplication {
    pub person_id: Uuid,
    pub membership_type_id: Uuid,
    pub category: String,
    /// Per un figlio: il genitore dichiara che l'altro è d'accordo (quando il tipo o un'informativa
    /// lo chiede).
    #[serde(default)]
    pub declaration: bool,
    /// I dati del modulo: quelli che chiede, come nella registrazione; vuoto = resta il dato della
    /// scheda.
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub sex: Option<Sex>,
    #[schema(value_type = Option<NaiveDate>)]
    pub birth_date: Option<laravel::time::civil::Date>,
    pub birth_place: Option<String>,
    pub birth_country: Option<String>,
    pub tax_code: Option<String>,
    pub citizenship: Option<String>,
    pub street: Option<String>,
    pub postal_code: Option<String>,
    pub city: Option<String>,
    pub province: Option<String>,
    pub country: Option<String>,
    /// I campi personalizzati del modulo, della persona e del socio, per chiave.
    #[serde(default)]
    #[schema(value_type = Object)]
    pub custom: Map<String, Value>,
    /// Le informative accettate.
    #[serde(default)]
    pub consents: Vec<Uuid>,
}

/// Il modulo dell'ente come lo vede chi compila, ciò che contiene e i valori fissi.
async fn form(
    current: &CurrentAccount,
) -> Result<(SignupFlow, Catalog, Vec<(String, Value)>), AppError> {
    let locale = &current.tenant.default_locale;
    let catalog = Catalog::load_for(locale, Form::Application).await?;
    let (flow, _) = current_of(Form::Application, current.tenant.id, locale, &catalog).await?;
    let fixed = fixed(&flow, crate::tenancy::today().await?);
    Ok((public(flow, &catalog), catalog, fixed))
}

fn values(p: Person, keys: &HashSet<String>) -> ApplicantValues {
    ApplicantValues {
        custom: p
            .custom
            .as_object()
            .map(|c| {
                c.iter()
                    .filter(|(k, _)| keys.contains(*k))
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            })
            .unwrap_or_default(),
        first_name: p.first_name,
        last_name: p.last_name,
        email: p.email,
        phone: p.phone,
        sex: p.sex,
        birth_date: p.birth_date.map(crate::support::time::to_naive),
        birth_place: p.birth_place,
        birth_country: p.birth_country,
        tax_code: p.tax_code,
        citizenship: p.citizenship,
        street: p.street,
        postal_code: p.postal_code,
        city: p.city,
        province: p.province,
        country: p.country,
    }
}

/// Le chiavi dei campi della persona chiesti dal modulo.
fn person_keys(flow: &SignupFlow, catalog: &Catalog) -> HashSet<String> {
    flow.steps
        .iter()
        .flat_map(|s| &s.items)
        .filter_map(|i| match i {
            SignupItem::Custom { key, .. } if !catalog.membership.contains(key) => {
                Some(key.clone())
            }
            _ => None,
        })
        .collect()
}

/// I tipi di tessera e, per sé e per i figli che si possono iscrivere, se sono già soci o hanno
/// una domanda in attesa. Basta l'accesso.
#[utoipa::path(get, path = "/portal/membership-applications", tag = "portal", security(("session" = [])),
    responses((status = 200, body = PortalMembershipApplications)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<PortalMembershipApplications>> {
    let types = list(&current.tenant.default_locale)
        .await?
        .into_iter()
        .filter(|t| t.active)
        .collect();
    let ids: Vec<Uuid> = family(current.person_id)
        .await?
        .into_iter()
        .filter(|p| p.can_enroll)
        .map(|p| p.id)
        .collect();
    // SQL: per ogni persona le entità di cui è socio e le domande in attesa, in jsonb
    let mut people: Vec<PortalApplicant> = crate::sql::query(
        "select p.id as person_id,
            (select coalesce(jsonb_agg(m.legal_entity_id), '[]') from membership m
              where m.person_id = p.id and m.ended_on is null) as member_of,
            (select coalesce(jsonb_agg(jsonb_build_object('legal_entity_id', a.legal_entity_id,
                'submitted_at', to_char(a.submitted_at, 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"')) order by a.submitted_at), '[]')
               from membership_application a where a.person_id = p.id and a.status = 'pending') as pending
         from person p where p.id = any($1)",
    )
    .bind(&ids)
    .all()
    .await?;
    let (flow, catalog, _) = form(&current).await?;
    let keys = person_keys(&flow, &catalog);
    for p in &mut people {
        p.values = values(Person::find_or_fail(p.person_id).await?, &keys);
    }
    let options = options(&current.tenant.default_locale).await?;
    Ok(Json(PortalMembershipApplications {
        types,
        people,
        steps: public_steps(flow, &catalog, &options),
    }))
}

/// Fa domanda di ammissione per sé o per un figlio che si può iscrivere; per un figlio firma chi
/// accede. La segreteria la decide come quelle dello sportello. Basta l'accesso.
#[utoipa::path(post, path = "/portal/membership-applications", tag = "portal",
    request_body = PortalMembershipApplication, security(("session" = [])),
    responses((status = 201, body = Saved), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`membership.invalid`: tipo spento o categoria che non è del tipo; come nella registrazione `person.*` e, con i campi in `fields`, `family_signup.required_missing`, `family_signup.consent_required`, `family_signup.field_unexpected`, `custom.value_invalid`"),
              (status = 409, body = ErrorBody, description = "`membership.already_member`, `membership.application_pending`, `person.tax_code_taken`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(a): Valid<PortalMembershipApplication>,
) -> laravel::Result<Created<Saved>> {
    let person = visible(current.person_id, a.person_id).await?;
    if !person.can_enroll {
        return Err(AppError::NotFound.into());
    }
    let ward = person.relation == "ward";
    let kind = list(&current.tenant.default_locale)
        .await?
        .into_iter()
        .find(|t| t.id == a.membership_type_id && t.active)
        .ok_or(AppError::MembershipInvalid)?;
    let category = a.category.trim().to_owned();
    let known = kind
        .categories
        .as_array()
        .is_some_and(|c| c.iter().any(|c| c["code"] == category.as_str()));
    if !known {
        return Err(AppError::MembershipInvalid.into());
    }

    // il modulo: quello che chiede, sopra i dati della scheda
    let (flow, catalog, fixed) = form(&current).await?;
    let sent = Signup {
        person: PersonInput {
            first_name: a.first_name.unwrap_or_default(),
            last_name: a.last_name.unwrap_or_default(),
            email: a.email,
            phone: a.phone,
            sex: a.sex,
            birth_date: a.birth_date,
            birth_place: a.birth_place,
            birth_country: a.birth_country,
            tax_code: a.tax_code,
            citizenship: a.citizenship,
            street: a.street,
            postal_code: a.postal_code,
            city: a.city,
            province: a.province,
            country: a.country,
            ..Default::default()
        },
        custom: a.custom,
        consents: a.consents,
    };
    let mut card = Person::find_or_fail(a.person_id).await?;
    let asked: HashSet<&str> = flow
        .steps
        .iter()
        .flat_map(|s| &s.items)
        .flat_map(|i| match i {
            SignupItem::Field { field, .. } => inputs(*field, &sent.person),
            _ => vec![],
        })
        .map(|(name, ..)| name)
        .collect();
    let merged = merge(&card, sent.person, &asked);
    // un dato obbligatorio già sulla scheda non serve rimandarlo
    let mut custom = sent.custom;
    for key in person_keys(&flow, &catalog) {
        let old = card.custom.get(&key).filter(|v| !is_empty(v));
        if let (Some(old), true) = (old, custom.get(&key).is_none_or(is_empty)) {
            custom.insert(key, old.clone());
        }
    }
    let items = check_items(
        &Signup {
            person: only(&merged, &asked),
            custom,
            consents: sent.consents,
        },
        &flow,
        &catalog,
    )?;
    check_texts(&merged)?;
    // un codice importato da verificare non blocca la domanda finché non lo si tocca
    let keep_code = !asked.contains("tax_code") && card.tax_code_status != "valid";
    let checked = validate(
        PersonInput {
            tax_code: if keep_code {
                None
            } else {
                merged.tax_code.clone()
            },
            ..merged
        },
        crate::tenancy::today().await?,
    )?;
    let lists = crate::actions::custom_fields::list_items().await?;
    let filled = items.finish(&catalog, &lists, checked)?;
    let (mut of_member, mut of_person) = (Map::new(), Map::new());
    for (key, value) in filled.custom.into_iter().chain(fixed) {
        let target = if catalog.membership.contains(&key) {
            &mut of_member
        } else {
            &mut of_person
        };
        target.insert(key, value);
    }

    let signatures = if ward {
        vec![SignatureInput {
            guardian_id: current.person_id,
            declaration: a.declaration,
        }]
    } else {
        vec![]
    };
    let id = submit(NewApplication {
        legal_entity_id: kind.legal_entity_id,
        who: Admittee::person(a.person_id),
        membership_type_id: kind.id,
        category: &category,
        channel: "online",
        account_id: current.id,
        signatures: &signatures,
        custom: of_member,
    })
    .await?;

    // i dati del modulo vanno sulla scheda, i consensi si registrano a nome di chi accede
    let p = filled.person;
    if !ward {
        crate::actions::portal::keeps_minority(a.person_id, card.birth_date, p.birth_date).await?;
    }
    let (tax_code, tax_code_status) = if keep_code {
        (card.tax_code.clone(), card.tax_code_status.clone())
    } else {
        (p.tax_code, "valid".to_owned())
    };
    update!(card {
        first_name: p.first_name,
        last_name: p.last_name,
        birth_date: p.birth_date,
        sex: p.sex,
        tax_code: tax_code,
        tax_code_status: tax_code_status,
        birth_place: p.birth_place,
        birth_country: p.birth_country,
        citizenship: p.citizenship,
        email: p.email,
        phone: p.phone,
        street: p.street,
        postal_code: p.postal_code,
        city: p.city,
        province: p.province,
        country: p.country.unwrap_or_else(|| "IT".into()),
    })
    .await
    .map_err(tax_code_taken)?;
    let id_person = a.person_id;
    write(&state, current.tenant.id, id_person, of_person, Map::new()).await?;
    for notice_id in filled.consents {
        if granted(id_person, notice_id).await? {
            continue;
        }
        let act = ConsentInput {
            notice_id,
            granted: true,
            given_by_person_id: ward.then_some(current.person_id),
            declaration: a.declaration,
        };
        record_act(
            id_person,
            &act,
            "online",
            Some(current.id),
            &Default::default(),
        )
        .await?;
    }
    Ok(Created(Saved { id }))
}

/// Solo i dati chiesti dal modulo, per confrontarli col modulo.
fn only(p: &PersonInput, asked: &HashSet<&str>) -> PersonInput {
    let keep = |name: &str, v: &Option<String>| v.clone().filter(|_| asked.contains(name));
    PersonInput {
        first_name: if asked.contains("first_name") {
            p.first_name.clone()
        } else {
            String::new()
        },
        last_name: if asked.contains("last_name") {
            p.last_name.clone()
        } else {
            String::new()
        },
        email: keep("email", &p.email),
        phone: keep("phone", &p.phone),
        sex: p.sex.filter(|_| asked.contains("sex")),
        birth_date: p.birth_date.filter(|_| asked.contains("birth_date")),
        birth_place: keep("birth_place", &p.birth_place),
        birth_country: keep("birth_country", &p.birth_country),
        tax_code: keep("tax_code", &p.tax_code),
        citizenship: keep("citizenship", &p.citizenship),
        street: keep("street", &p.street),
        postal_code: keep("postal_code", &p.postal_code),
        city: keep("city", &p.city),
        province: keep("province", &p.province),
        country: keep("country", &p.country),
        ..Default::default()
    }
}

/// I dati della scheda con sopra quelli chiesti dal modulo e compilati: un campo lasciato vuoto
/// tiene il dato di prima.
// shortcut: dal modulo un dato non si svuota, lo si toglie da «I miei dati»
fn merge(card: &Person, sent: PersonInput, asked: &HashSet<&str>) -> PersonInput {
    let pick = |name: &str, new: Option<String>, old: &Option<String>| match new
        .filter(|v| asked.contains(name) && !v.trim().is_empty())
    {
        Some(v) => Some(v),
        None => old.clone(),
    };
    let name = |field: &str, new: String, old: &str| {
        if asked.contains(field) && !new.trim().is_empty() {
            new
        } else {
            old.to_owned()
        }
    };
    // con un codice fiscale nuovo, nascita e sesso non chiesti si rileggono da lì
    let new_code = asked.contains("tax_code")
        && sent.tax_code.as_deref().is_some_and(|c| {
            !c.trim().is_empty() && Some(c.trim().to_uppercase()) != card.tax_code
        });
    let derived = |field: &str| new_code && !asked.contains(field);
    PersonInput {
        first_name: name("first_name", sent.first_name, &card.first_name),
        last_name: name("last_name", sent.last_name, &card.last_name),
        email: pick("email", sent.email, &card.email),
        phone: pick("phone", sent.phone, &card.phone),
        sex: sent
            .sex
            .filter(|_| asked.contains("sex"))
            .or(card.sex.filter(|_| !derived("sex"))),
        birth_date: sent
            .birth_date
            .filter(|_| asked.contains("birth_date"))
            .or(card.birth_date.filter(|_| !derived("birth_date"))),
        birth_place: pick("birth_place", sent.birth_place, &card.birth_place),
        birth_country: pick("birth_country", sent.birth_country, &card.birth_country),
        tax_code: pick("tax_code", sent.tax_code, &card.tax_code),
        citizenship: pick("citizenship", sent.citizenship, &card.citizenship),
        street: pick("street", sent.street, &card.street),
        postal_code: pick("postal_code", sent.postal_code, &card.postal_code),
        city: pick("city", sent.city, &card.city),
        province: pick("province", sent.province, &card.province),
        country: pick("country", sent.country, &Some(card.country.clone())),
        ..Default::default()
    }
}

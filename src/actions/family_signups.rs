//! I dati della registrazione di una famiglia oltre a nome, cognome ed email: si controllano subito,
//! si tengono cifrati e si scrivono sulla scheda solo quando la persona apre il link dell'invito e
//! sceglie la password. Chi conosce nome ed email di un altro può comunque inviarli al posto suo: per
//! questo la pagina dell'invito dice che i dati e i consensi inviati si salvano lì.

use std::collections::{HashMap, HashSet};

use chrono::{Months, NaiveDate};
use laravel::db::{self, col};
use laravel::model::update;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::AppState;
use crate::actions::consents::{ConsentInput, record_act};
use crate::actions::custom_fields::{
    PrivacyClass, check_value, defs, list_items, special_values, write,
};
use crate::actions::data::family_signups as data;
use crate::actions::persons::{PersonInput, tax_code_taken, validate};
use crate::actions::signup_flow::{Catalog, SignupField, SignupFlow, SignupItem};
use crate::crypto;
use crate::error::AppError;
use crate::models::{Account, Consent, Notice, Person};
use crate::sql::savepoint;
use crate::support::time::{from_utc, to_naive};
use crate::tenancy::logged;

const CONTEXT: &str = "family_signup";

/// Dopo quanti giorni si cancellano i dati di chi non ha aperto il link (che vale 7 giorni).
const KEEP_DAYS: i32 = 30;

/// I caratteri di un testo della scheda, come nei campi personalizzati di una riga.
const MAX_TEXT: usize = 200;

/// I dati inviati con la registrazione.
#[derive(Serialize, Deserialize)]
pub struct Signup {
    pub person: PersonInput,
    pub custom: Map<String, Value>,
    /// Le informative accettate.
    pub consents: Vec<Uuid>,
}

fn refused(code: &'static str, fields: Vec<String>) -> AppError {
    AppError::FamilySignup { code, fields }
}

/// Controlla i dati con il flusso che la persona ha visto (`signup_flow::public`) e li normalizza.
pub fn check(
    sent: Signup,
    flow: &SignupFlow,
    catalog: &Catalog,
    lists: &HashMap<Uuid, Vec<String>>,
    today: NaiveDate,
) -> Result<Signup, AppError> {
    let custom: Map<String, Value> = sent
        .custom
        .into_iter()
        .filter(|(_, v)| !is_empty(v))
        .collect();
    let consents: HashSet<Uuid> = sent.consents.into_iter().collect();
    let items: Vec<&SignupItem> = flow.steps.iter().flat_map(|s| &s.items).collect();

    let mut allowed: HashSet<String> = HashSet::new();
    let mut missing = vec![];
    let mut refused_consents = vec![];
    for item in items {
        match item {
            SignupItem::Field { field, required } => {
                for (name, filled, needed) in inputs(*field, &sent.person) {
                    if *required && needed && !filled {
                        missing.push(name.to_owned());
                    }
                    allowed.insert(name.to_owned());
                }
            }
            SignupItem::Custom { key, required } => {
                let name = format!("custom.{key}");
                if *required && !custom.contains_key(key) {
                    missing.push(name.clone());
                }
                allowed.insert(name);
            }
            SignupItem::Consent { kind, required } => {
                for notice in catalog.notices_of(kind) {
                    let name = format!("consents.{}", notice.id);
                    if *required && !consents.contains(&notice.id) {
                        refused_consents.push(name.clone());
                    }
                    allowed.insert(name);
                }
            }
            SignupItem::Text { .. } => {}
        }
    }

    let unexpected: Vec<String> = ALL_FIELDS
        .iter()
        .flat_map(|f| inputs(*f, &sent.person))
        .filter(|(_, filled, _)| *filled)
        .map(|(name, ..)| name.to_owned())
        .chain(custom.keys().map(|k| format!("custom.{k}")))
        .chain(consents.iter().map(|id| format!("consents.{id}")))
        .filter(|name| !allowed.contains(name))
        .collect();
    if !unexpected.is_empty() {
        return Err(refused("family_signup.field_unexpected", unexpected));
    }
    if !missing.is_empty() {
        return Err(refused("family_signup.required_missing", missing));
    }

    // la data di nascita può venire anche dal codice fiscale: l'errore va sul campo compilato
    let born_field = match sent.person.birth_date {
        Some(_) => "birth_date",
        None => "tax_code",
    };
    let long: Vec<String> = [
        ("first_name", Some(&sent.person.first_name)),
        ("last_name", Some(&sent.person.last_name)),
        ("birth_place", sent.person.birth_place.as_ref()),
        ("street", sent.person.street.as_ref()),
        ("postal_code", sent.person.postal_code.as_ref()),
        ("city", sent.person.city.as_ref()),
        ("province", sent.person.province.as_ref()),
    ]
    .into_iter()
    .filter(|(_, v)| v.is_some_and(|v| v.chars().count() > MAX_TEXT))
    .map(|(name, _)| name.to_owned())
    .collect();
    if !long.is_empty() {
        return Err(refused("custom.value_invalid", long));
    }
    let person = validate(sent.person, today)?;
    let adult_from = today.checked_sub_months(Months::new(18 * 12));
    let minor = |born: NaiveDate| adult_from.is_some_and(|limit| born > limit);
    if person.birth_date.map(to_naive).is_some_and(minor) {
        return Err(refused("family_signup.adult_only", vec![born_field.into()]));
    }
    let wrong: Vec<String> = custom
        .iter()
        .filter(|(k, v)| catalog.field(k).is_none_or(|f| !check_value(f, v, lists)))
        .map(|(k, _)| format!("custom.{k}"))
        .collect();
    if !wrong.is_empty() {
        return Err(refused("custom.value_invalid", wrong));
    }
    if !refused_consents.is_empty() {
        return Err(refused("family_signup.consent_required", refused_consents));
    }
    Ok(Signup {
        person,
        custom,
        consents: consents.into_iter().collect(),
    })
}

const ALL_FIELDS: [SignupField; 11] = [
    SignupField::FirstName,
    SignupField::LastName,
    SignupField::Email,
    SignupField::Phone,
    SignupField::Sex,
    SignupField::BirthDate,
    SignupField::BirthPlace,
    SignupField::BirthCountry,
    SignupField::TaxCode,
    SignupField::Citizenship,
    SignupField::Address,
];

/// Gli input di una voce: nome, se è compilato, se serve quando la voce è obbligatoria (la provincia
/// manca all'estero, il paese vuoto è l'Italia).
fn inputs(field: SignupField, p: &PersonInput) -> Vec<(&'static str, bool, bool)> {
    let text = |v: &Option<String>| v.as_deref().is_some_and(|v| !v.trim().is_empty());
    let one = |name, filled| vec![(name, filled, true)];
    match field {
        SignupField::FirstName => one("first_name", !p.first_name.trim().is_empty()),
        SignupField::LastName => one("last_name", !p.last_name.trim().is_empty()),
        SignupField::Email => one("email", text(&p.email)),
        SignupField::Phone => one("phone", text(&p.phone)),
        SignupField::Sex => one("sex", p.sex.is_some()),
        SignupField::BirthDate => one("birth_date", p.birth_date.is_some()),
        SignupField::BirthPlace => one("birth_place", text(&p.birth_place)),
        SignupField::BirthCountry => one("birth_country", text(&p.birth_country)),
        SignupField::TaxCode => one("tax_code", text(&p.tax_code)),
        SignupField::Citizenship => one("citizenship", text(&p.citizenship)),
        SignupField::Address => vec![
            ("street", text(&p.street), true),
            ("postal_code", text(&p.postal_code), true),
            ("city", text(&p.city), true),
            ("province", text(&p.province), false),
            ("country", text(&p.country), false),
        ],
    }
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(list) => list.is_empty(),
        _ => false,
    }
}

/// Tiene da parte i dati finché la persona non apre il link; una registrazione nuova sostituisce
/// quella di prima.
pub async fn keep(
    state: &AppState,
    tenant: Uuid,
    person: Uuid,
    signup: &Signup,
) -> Result<(), AppError> {
    let plain = serde_json::to_vec(signup).map_err(|e| AppError::Internal(e.to_string()))?;
    let enc = crypto::encrypt(&state.master_key, tenant, CONTEXT, &plain).await?;
    Ok(data::keep(person, enc).await?)
}

/// Scrive sulla scheda i dati della registrazione, se ce ne sono, e li toglie dall'attesa. Un dato che
/// non si può più scrivere resta nel log e non ferma chi sta entrando.
pub async fn apply(
    state: &AppState,
    tenant: Uuid,
    locale: &str,
    account: Uuid,
) -> Result<(), AppError> {
    let person = Account::find_or_fail(account).await?.person_id;
    let Some((enc, sent_at)) = data::take(person).await? else {
        return Ok(());
    };
    let read = async {
        let plain = crypto::decrypt(&state.master_key, tenant, CONTEXT, &enc).await?;
        serde_json::from_slice::<Signup>(&plain).map_err(|e| AppError::Internal(e.to_string()))
    };
    let Some(signup) = logged(
        tenant,
        "registrazione: dati in attesa",
        read.await.map(Some),
    ) else {
        return Ok(());
    };
    logged(
        tenant,
        "registrazione: anagrafica",
        savepoint(async || fill_person(person, signup.person).await).await,
    );
    logged(
        tenant,
        "registrazione: campi personalizzati",
        savepoint(async || fill_custom(state, tenant, locale, person, signup.custom).await).await,
    );
    for notice in signup.consents {
        logged(
            tenant,
            "registrazione: consenso",
            savepoint(async || consent(person, notice, account, from_utc(sent_at)).await).await,
        );
    }
    Ok(())
}

/// Riempie solo i campi vuoti della scheda: ciò che la segreteria ha già scritto resta.
async fn fill_person(id: Uuid, sent: PersonInput) -> Result<(), AppError> {
    let person = Person::find_or_fail(id).await?;
    // nascita, sesso e codice fiscale devono dire la stessa cosa: se con quelli già scritti non
    // tornano, restano quelli
    let identity = validate(
        PersonInput {
            first_name: person.first_name.clone(),
            last_name: person.last_name.clone(),
            birth_date: person.birth_date.or(sent.birth_date),
            sex: person.sex.or(sent.sex),
            // un codice ancora da verificare non smentisce gli altri dati
            tax_code: person
                .tax_code
                .clone()
                .filter(|_| person.tax_code_status == "valid")
                .or(sent.tax_code.clone()),
            ..Default::default()
        },
        crate::tenancy::today_offline(),
    );
    let (birth_date, sex, tax_code) = match identity {
        Ok(i) => (i.birth_date, i.sex, i.tax_code),
        Err(_) => (person.birth_date, person.sex, person.tax_code.clone()),
    };
    // l'indirizzo è un blocco solo: la via di uno col comune di un altro non esiste
    let no_address = [
        &person.street,
        &person.postal_code,
        &person.city,
        &person.province,
    ]
    .iter()
    .all(|v| v.is_none());
    let sent_address = [&sent.street, &sent.postal_code, &sent.city, &sent.province]
        .iter()
        .any(|v| v.is_some());
    let (street, postal_code, city, province, country) = if no_address && sent_address {
        (
            sent.street,
            sent.postal_code,
            sent.city,
            sent.province,
            sent.country.unwrap_or_else(|| "IT".into()),
        )
    } else {
        (
            person.street.clone(),
            person.postal_code.clone(),
            person.city.clone(),
            person.province.clone(),
            person.country.clone(),
        )
    };
    let new_code = person.tax_code.is_none() && tax_code.is_some();
    update!(Person::query().filter(Person::id.eq(id)) {
        birth_date: birth_date,
        sex: sex,
        birth_place: person.birth_place.or(sent.birth_place),
        birth_country: person.birth_country.or(sent.birth_country),
        citizenship: person.citizenship.or(sent.citizenship),
        phone: person.phone.or(sent.phone),
        street: street,
        postal_code: postal_code,
        city: city,
        province: province,
        country: country,
    })
    .await?;
    if !new_code {
        return Ok(());
    }
    // il codice fiscale a parte: se è già di un'altra scheda (un doppione) il resto si salva lo stesso
    savepoint(async || {
        update!(Person::query().filter(Person::id.eq(id)) {
            tax_code: tax_code,
            tax_code_status: "valid",
        })
        .await
        .map_err(tax_code_taken)?;
        Ok(())
    })
    .await
    .or_else(|e: AppError| {
        tracing::warn!(error = %e, "registrazione: codice fiscale non salvato");
        Ok(())
    })
}

/// I campi personalizzati senza un valore, con le definizioni di adesso (nel frattempo l'ente può
/// aver spento un campo o tolto una voce).
async fn fill_custom(
    state: &AppState,
    tenant: Uuid,
    locale: &str,
    id: Uuid,
    sent: Map<String, Value>,
) -> Result<(), AppError> {
    if sent.is_empty() {
        return Ok(());
    }
    let person = Person::find_or_fail(id).await?;
    let written = special_values(state, tenant, &person).await?;
    let (fields, lists) = (defs(locale).await?, list_items().await?);
    let (mut common, mut special) = (Map::new(), Map::new());
    for (key, value) in sent {
        let Some(f) = fields.iter().find(|f| f.key == key && f.active) else {
            continue;
        };
        if !check_value(f, &value, &lists) {
            continue;
        }
        let is_special = f.privacy_class == PrivacyClass::Special;
        let taken = if is_special {
            written.contains_key(&key)
        } else {
            person.custom.get(&key).is_some()
        };
        if !taken {
            let target = if is_special {
                &mut special
            } else {
                &mut common
            };
            target.insert(key, value);
        }
    }
    write(state, tenant, id, common, special).await
}

/// Il consenso dato con la registrazione, a nome dell'account; un'informativa ritirata nel
/// frattempo si salta, e così una su cui la persona si è già espressa dopo (per esempio un rifiuto
/// allo sportello).
async fn consent(
    person: Uuid,
    notice_id: Uuid,
    account: Uuid,
    sent_at: Timestamp,
) -> Result<(), AppError> {
    let in_force = Notice::find(notice_id)
        .await?
        .is_some_and(|n| n.published_at.is_some() && n.retired_at.is_none());
    let decided = Consent::query()
        .filter(Consent::person_id.eq(person) & Consent::notice_id.eq(notice_id))
        .filter(Consent::recorded_at.gt(sent_at))
        .exists()
        .await?;
    if !in_force || decided {
        return Ok(());
    }
    let act = ConsentInput {
        notice_id,
        granted: true,
        given_by_person_id: None,
        declaration: false,
    };
    record_act(person, &act, "online", Some(account)).await
}

/// Cancella i dati di chi non ha mai aperto il link (lavoro periodico).
pub async fn expire() -> Result<u64, AppError> {
    let tenants: Vec<Uuid> = db::table("platform.tenant")
        .filter(col("status").eq("active"))
        .pluck("id")
        .await?;
    let mut expired = 0;
    for tenant in tenants {
        let one = crate::tenancy::run(tenant, async || {
            Ok::<_, AppError>(data::expire(KEEP_DAYS).await?)
        })
        .await;
        expired += logged(tenant, "registrazioni scadute", one);
    }
    Ok(expired)
}

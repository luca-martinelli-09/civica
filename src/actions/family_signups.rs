//! I dati della registrazione di una famiglia oltre a nome, cognome ed email: si controllano subito,
//! si tengono cifrati e si scrivono sulla scheda solo quando la persona apre il link dell'invito e
//! sceglie la password ([`apply`]). Chi un account attivo ce l'ha già li ritrova nel portale e decide
//! lui se aggiungerli ([`pending`], [`accept`]). Chi conosce nome ed email di un altro può comunque
//! inviarli al posto suo: per questo la pagina dell'invito dice che i dati e i consensi inviati si
//! salvano lì, e a chi è già entrato si chiede conferma.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Months, NaiveDate, Utc};
use laravel::db::{self, col};
use laravel::model::update;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::AppState;
use crate::actions::consents::{ConsentInput, record_act};
use crate::actions::custom_fields::{
    FieldDef, PrivacyClass, check_value, defs, list_items, special_values, write,
};
use crate::actions::data::family_signups as data;
use crate::actions::persons::{PersonInput, tax_code_taken, validate};
use crate::actions::signup_flow::{Catalog, SignupField, SignupFlow, SignupItem, SignupNotice};
use crate::crypto;
use crate::error::AppError;
use crate::models::{Account, Consent, Notice, Person, Sex};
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

pub(crate) fn refused(code: &'static str, fields: Vec<String>) -> AppError {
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
    let items = check_items(&sent, flow, catalog)?;
    // la data di nascita può venire anche dal codice fiscale: l'errore va sul campo compilato
    let born_field = match sent.person.birth_date {
        Some(_) => "birth_date",
        None => "tax_code",
    };
    check_texts(&sent.person)?;
    let person = validate(sent.person, today)?;
    let adult_from = today.checked_sub_months(Months::new(18 * 12));
    let minor = |born: NaiveDate| adult_from.is_some_and(|limit| born > limit);
    if person.birth_date.map(to_naive).is_some_and(minor) {
        return Err(refused("family_signup.adult_only", vec![born_field.into()]));
    }
    items.finish(catalog, lists, person)
}

/// I dati inviati confrontati col flusso: niente di più, niente di meno.
pub(crate) struct Items {
    custom: Map<String, Value>,
    consents: HashSet<Uuid>,
    refused_consents: Vec<String>,
}

impl Items {
    /// Gli ultimi controlli, dopo l'anagrafica: i valori dei campi e i consensi obbligatori.
    pub(crate) fn finish(
        self,
        catalog: &Catalog,
        lists: &HashMap<Uuid, Vec<String>>,
        person: PersonInput,
    ) -> Result<Signup, AppError> {
        let wrong: Vec<String> = self
            .custom
            .iter()
            .filter(|(k, v)| catalog.field(k).is_none_or(|f| !check_value(f, v, lists)))
            .map(|(k, _)| format!("custom.{k}"))
            .collect();
        if !wrong.is_empty() {
            return Err(refused("custom.value_invalid", wrong));
        }
        if !self.refused_consents.is_empty() {
            return Err(refused(
                "family_signup.consent_required",
                self.refused_consents,
            ));
        }
        Ok(Signup {
            person,
            custom: self.custom,
            consents: self.consents.into_iter().collect(),
        })
    }
}

/// Le voci inviate contro il flusso: niente fuori dal flusso, gli obbligatori compilati.
pub(crate) fn check_items(
    sent: &Signup,
    flow: &SignupFlow,
    catalog: &Catalog,
) -> Result<Items, AppError> {
    let custom: Map<String, Value> = sent
        .custom
        .iter()
        .filter(|(_, v)| !is_empty(v))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let consents: HashSet<Uuid> = sent.consents.iter().copied().collect();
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
            SignupItem::Custom { key, required, .. } => {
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
    Ok(Items {
        custom,
        consents,
        refused_consents,
    })
}

/// I testi della scheda non più lunghi di quelli dei campi personalizzati.
pub(crate) fn check_texts(p: &PersonInput) -> Result<(), AppError> {
    let long: Vec<String> = [
        ("first_name", Some(&p.first_name)),
        ("last_name", Some(&p.last_name)),
        ("birth_place", p.birth_place.as_ref()),
        ("street", p.street.as_ref()),
        ("postal_code", p.postal_code.as_ref()),
        ("city", p.city.as_ref()),
        ("province", p.province.as_ref()),
    ]
    .into_iter()
    .filter(|(_, v)| v.is_some_and(|v| v.chars().count() > MAX_TEXT))
    .map(|(name, _)| name.to_owned())
    .collect();
    if long.is_empty() {
        Ok(())
    } else {
        Err(refused("custom.value_invalid", long))
    }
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
pub(crate) fn inputs(field: SignupField, p: &PersonInput) -> Vec<(&'static str, bool, bool)> {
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

/// La scheda ha questo dato? Un indirizzo c'è se ha via, CAP e comune.
pub(crate) fn has_field(person: &Person, field: SignupField) -> bool {
    let card = PersonInput {
        first_name: person.first_name.clone(),
        last_name: person.last_name.clone(),
        birth_date: person.birth_date,
        sex: person.sex,
        tax_code: person.tax_code.clone(),
        birth_place: person.birth_place.clone(),
        birth_country: person.birth_country.clone(),
        citizenship: person.citizenship.clone(),
        email: person.email.clone(),
        phone: person.phone.clone(),
        street: person.street.clone(),
        postal_code: person.postal_code.clone(),
        city: person.city.clone(),
        ..Default::default()
    };
    inputs(field, &card)
        .iter()
        .all(|(_, filled, needed)| *filled || !needed)
}

pub(crate) fn is_empty(value: &Value) -> bool {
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
    // la scheda di chi l'ente conosce già non la cambia chi ne sa nome ed email: i dati restano in
    // attesa, e li conferma lui dal portale
    if data::known(person).await? {
        return Ok(());
    }
    let Some((enc, sent_at)) = data::take(person).await? else {
        return Ok(());
    };
    let Some(signup) = logged(
        tenant,
        "registrazione: dati in attesa",
        read(state, tenant, &enc).await.map(Some),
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

async fn read(state: &AppState, tenant: Uuid, enc: &[u8]) -> Result<Signup, AppError> {
    let plain = crypto::decrypt(&state.master_key, tenant, CONTEXT, enc).await?;
    serde_json::from_slice(&plain).map_err(|e| AppError::Internal(e.to_string()))
}

/// I dati anagrafici che si aggiungerebbero alla scheda; `null` = niente da aggiungere.
#[derive(Serialize, utoipa::ToSchema)]
pub struct SignupAdditions {
    pub birth_date: Option<NaiveDate>,
    pub sex: Option<Sex>,
    pub birth_place: Option<String>,
    pub birth_country: Option<String>,
    pub citizenship: Option<String>,
    pub tax_code: Option<String>,
    pub phone: Option<String>,
    pub street: Option<String>,
    pub postal_code: Option<String>,
    pub city: Option<String>,
    pub province: Option<String>,
    /// Solo insieme all'indirizzo.
    pub country: Option<String>,
}

impl SignupAdditions {
    fn is_empty(&self) -> bool {
        self.birth_date.is_none()
            && self.sex.is_none()
            && [
                &self.birth_place,
                &self.birth_country,
                &self.citizenship,
                &self.tax_code,
                &self.phone,
                &self.street,
                &self.postal_code,
                &self.city,
                &self.province,
            ]
            .iter()
            .all(|v| v.is_none())
    }
}

/// Ciò che una registrazione in attesa aggiungerebbe alla scheda.
pub struct Pending {
    pub sent_at: DateTime<Utc>,
    pub person: SignupAdditions,
    pub custom: Vec<(FieldDef, Value)>,
    pub consents: Vec<SignupNotice>,
}

/// La registrazione in attesa della persona, se aggiungerebbe qualcosa.
pub async fn pending(
    state: &AppState,
    tenant: Uuid,
    locale: &str,
    person: Uuid,
) -> Result<Option<Pending>, AppError> {
    let Some((enc, sent_at)) = data::waiting(person).await? else {
        return Ok(None);
    };
    let signup = read(state, tenant, &enc).await?;
    let found = additions(state, tenant, locale, person, signup, sent_at).await?;
    let empty = found.person.is_empty() && found.custom.is_empty() && found.consents.is_empty();
    Ok((!empty).then_some(found))
}

async fn additions(
    state: &AppState,
    tenant: Uuid,
    locale: &str,
    id: Uuid,
    sent: Signup,
    sent_at: DateTime<Utc>,
) -> Result<Pending, AppError> {
    let card = Person::find_or_fail(id).await?;
    let custom = new_custom(state, tenant, locale, &card, sent.custom).await?;
    let mut consents = vec![];
    for notice in data::notices(locale).await? {
        if sent.consents.contains(&notice.id)
            && can_record(id, notice.id, from_utc(sent_at)).await?
            && !granted(id, notice.id).await?
        {
            consents.push(notice);
        }
    }
    let new = merged(&card, sent.person);
    let address = new.street != card.street
        || new.postal_code != card.postal_code
        || new.city != card.city
        || new.province != card.province;
    // un codice che è già di un'altra scheda non si scriverà (`fill_person`)
    let tax_code = match new.tax_code.filter(|_| card.tax_code.is_none()) {
        Some(code) => {
            let taken = Person::query()
                .filter(Person::tax_code.eq(code.clone()))
                .exists()
                .await?;
            (!taken).then_some(code)
        }
        None => None,
    };
    Ok(Pending {
        sent_at,
        person: SignupAdditions {
            birth_date: new
                .birth_date
                .filter(|_| card.birth_date.is_none())
                .map(to_naive),
            sex: new.sex.filter(|_| card.sex.is_none()),
            birth_place: new.birth_place.filter(|_| card.birth_place.is_none()),
            birth_country: new.birth_country.filter(|_| card.birth_country.is_none()),
            citizenship: new.citizenship.filter(|_| card.citizenship.is_none()),
            tax_code,
            phone: new.phone.filter(|_| card.phone.is_none()),
            street: new.street.filter(|_| address),
            postal_code: new.postal_code.filter(|_| address),
            city: new.city.filter(|_| address),
            province: new.province.filter(|_| address),
            country: new.country.filter(|_| address),
        },
        custom,
        consents,
    })
}

/// Aggiunge alla scheda i dati che la persona ha visto e confermato (`sent_at`): se nel frattempo è
/// arrivata un'altra registrazione, anche di un estraneo, non si scrive niente.
pub async fn accept(
    state: &AppState,
    tenant: Uuid,
    locale: &str,
    account: Uuid,
    person: Uuid,
    sent_at: Timestamp,
) -> Result<(), AppError> {
    let (enc, at) = data::take(person).await?.ok_or(AppError::NotFound)?;
    if from_utc(at) != sent_at {
        return Err(refused("family_signup.replaced", vec![]));
    }
    let signup = read(state, tenant, &enc).await?;
    let anagraphic = signup.person.clone();
    let new = additions(state, tenant, locale, person, signup, at).await?;
    fill_person(person, anagraphic).await?;
    write_custom(state, tenant, person, new.custom).await?;
    for notice in new.consents {
        consent(person, notice.id, account, sent_at).await?;
    }
    Ok(())
}

/// Toglie la registrazione in attesa senza scrivere niente.
pub async fn discard(person: Uuid) -> Result<(), AppError> {
    data::take(person).await?;
    Ok(())
}

/// La scheda con i campi vuoti riempiti dai dati inviati: ciò che la segreteria ha già scritto resta.
fn merged(person: &Person, sent: PersonInput) -> PersonInput {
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
    PersonInput {
        first_name: person.first_name.clone(),
        last_name: person.last_name.clone(),
        birth_date,
        sex,
        tax_code: person.tax_code.clone().or(tax_code),
        birth_place: person.birth_place.clone().or(sent.birth_place),
        birth_country: person.birth_country.clone().or(sent.birth_country),
        citizenship: person.citizenship.clone().or(sent.citizenship),
        email: person.email.clone(),
        phone: person.phone.clone().or(sent.phone),
        street,
        postal_code,
        city,
        province,
        country: Some(country),
        preferred_locale: None,
        custom: None,
    }
}

/// Riempie i campi vuoti della scheda (`merged`).
async fn fill_person(id: Uuid, sent: PersonInput) -> Result<(), AppError> {
    let person = Person::find_or_fail(id).await?;
    let new = merged(&person, sent);
    let tax_code = new.tax_code.filter(|_| person.tax_code.is_none());
    let new_code = tax_code.is_some();
    update!(Person::query().filter(Person::id.eq(id)) {
        birth_date: new.birth_date,
        sex: new.sex,
        birth_place: new.birth_place,
        birth_country: new.birth_country,
        citizenship: new.citizenship,
        phone: new.phone,
        street: new.street,
        postal_code: new.postal_code,
        city: new.city,
        province: new.province,
        country: new.country.unwrap_or(person.country),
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

async fn fill_custom(
    state: &AppState,
    tenant: Uuid,
    locale: &str,
    id: Uuid,
    sent: Map<String, Value>,
) -> Result<(), AppError> {
    let person = Person::find_or_fail(id).await?;
    let new = new_custom(state, tenant, locale, &person, sent).await?;
    write_custom(state, tenant, id, new).await
}

async fn write_custom(
    state: &AppState,
    tenant: Uuid,
    id: Uuid,
    new: Vec<(FieldDef, Value)>,
) -> Result<(), AppError> {
    let (special, common): (Vec<_>, Vec<_>) = new
        .into_iter()
        .partition(|(f, _)| f.privacy_class == PrivacyClass::Special);
    let by_key = |list: Vec<(FieldDef, Value)>| list.into_iter().map(|(f, v)| (f.key, v)).collect();
    write(state, tenant, id, by_key(common), by_key(special)).await
}

/// I campi personalizzati inviati che sulla scheda non hanno un valore, con le definizioni di adesso
/// (nel frattempo l'ente può aver spento un campo o tolto una voce).
async fn new_custom(
    state: &AppState,
    tenant: Uuid,
    locale: &str,
    person: &Person,
    mut sent: Map<String, Value>,
) -> Result<Vec<(FieldDef, Value)>, AppError> {
    if sent.is_empty() {
        return Ok(vec![]);
    }
    let written = special_values(state, tenant, person).await?;
    let lists = list_items().await?;
    Ok(defs(locale)
        .await?
        .into_iter()
        .filter(|f| f.active)
        .filter_map(|f| sent.remove(&f.key).map(|v| (f, v)))
        .filter(|(f, v)| {
            let taken = match f.privacy_class {
                PrivacyClass::Special => written.contains_key(&f.key),
                _ => person.custom.get(&f.key).is_some(),
            };
            !taken && check_value(f, v, &lists)
        })
        .collect())
}

/// Il consenso inviato si può ancora registrare? No se l'informativa è stata ritirata nel frattempo,
/// né se la persona si è già espressa dopo (per esempio un rifiuto allo sportello).
async fn can_record(person: Uuid, notice: Uuid, sent_at: Timestamp) -> Result<bool, AppError> {
    let in_force = Notice::find(notice)
        .await?
        .is_some_and(|n| n.published_at.is_some() && n.retired_at.is_none());
    let decided = Consent::query()
        .filter(Consent::person_id.eq(person) & Consent::notice_id.eq(notice))
        .filter(Consent::recorded_at.gt(sent_at))
        .exists()
        .await?;
    Ok(in_force && !decided)
}

/// La persona ha già dato questo consenso e non l'ha revocato.
pub(crate) async fn granted(person: Uuid, notice: Uuid) -> Result<bool, AppError> {
    let acts = Consent::query()
        .filter(Consent::person_id.eq(person) & Consent::notice_id.eq(notice))
        .get()
        .await?;
    Ok(acts
        .iter()
        .max_by_key(|c| (c.given_on, c.recorded_at))
        .is_some_and(|c| c.granted))
}

/// Il consenso dato con la registrazione, a nome dell'account, se si può ancora registrare.
async fn consent(
    person: Uuid,
    notice_id: Uuid,
    account: Uuid,
    sent_at: Timestamp,
) -> Result<(), AppError> {
    if !can_record(person, notice_id, sent_at).await? {
        return Ok(());
    }
    let act = ConsentInput {
        notice_id,
        granted: true,
        given_by_person_id: None,
        declaration: false,
    };
    record_act(person, &act, "online", Some(account), &Default::default()).await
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

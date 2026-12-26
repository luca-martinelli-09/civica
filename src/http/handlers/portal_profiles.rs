//! «I miei dati» dal portale: anagrafica, contatti, indirizzo e consensi di chi accede e dei suoi
//! figli. Anagrafica, contatti e indirizzo li cambia chi accede per sé e per i figli che può
//! iscrivere; i consensi li dà l'interessato che decide da sé o il tutore che firma.
//! Le modifiche finiscono nello storico (audit) con l'account.

use chrono::NaiveDate;
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::Params;
use laravel::validation::Sometimes;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::contacts::clean_value;
use crate::actions::persons::{PersonInput, tax_code_taken, validate};
use crate::actions::portal::{PortalPerson, editable, visible};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::http::handlers::contact_points::ContactPoint;
use crate::http::handlers::person_consents::{PersonConsent, consents_of};
use crate::http::handlers::person_relations::trim;
use crate::models;

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalProfile {
    pub person: PortalPerson,
    /// Chi accede può cambiarne anagrafica, contatti e indirizzo: sé stesso sempre, un figlio se
    /// può iscriverlo.
    pub editable: bool,
    /// Chi accede può dare o revocare i consensi del figlio (tutore che firma); per sé sempre vero,
    /// ma finché non ha l'età per decidere da sé (`subject_decides`) il consenso lo dà un tutore.
    pub can_sign: bool,
    pub birth_date: Option<NaiveDate>,
    pub sex: Option<models::Sex>,
    pub tax_code: Option<String>,
    pub birth_place: Option<String>,
    pub birth_country: Option<String>,
    pub citizenship: Option<String>,
    pub email: Option<String>,
    pub phone: Option<String>,
    pub street: Option<String>,
    pub postal_code: Option<String>,
    pub city: Option<String>,
    pub province: Option<String>,
    pub country: String,
    /// Gli altri recapiti, oltre a email e telefono principali.
    pub contact_points: Vec<ContactPoint>,
    pub consents: Vec<PersonConsent>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PortalProfileInput {
    /// Anagrafica: un campo assente resta com'è. Nome e cognome, se inviati, non possono essere vuoti.
    #[validate(required.message("person.name_required"))]
    #[schema(value_type = String, required = false)]
    pub first_name: Sometimes<String>,
    #[validate(required.message("person.name_required"))]
    #[schema(value_type = String, required = false)]
    pub last_name: Sometimes<String>,
    /// `null` svuota. Con il codice fiscale, se manca si legge da lì e se c'è deve coincidere.
    #[schema(value_type = Option<NaiveDate>, nullable)]
    pub birth_date: Sometimes<Option<laravel::time::civil::Date>>,
    /// `null` svuota; con il codice fiscale, se manca si legge da lì e se c'è deve coincidere.
    #[schema(value_type = Option<models::Sex>, nullable)]
    pub sex: Sometimes<Option<models::Sex>>,
    #[schema(value_type = Option<String>, nullable)]
    pub birth_place: Sometimes<Option<String>>,
    /// Codici ISO 3166 a due lettere; `null` svuota.
    #[schema(value_type = Option<String>, nullable)]
    pub birth_country: Sometimes<Option<String>>,
    /// `null` svuota; controllato come nel gestionale (formato e coerenza con nascita e sesso).
    #[schema(value_type = Option<String>, nullable)]
    pub tax_code: Sometimes<Option<String>>,
    #[schema(value_type = Option<String>, nullable)]
    pub citizenship: Sometimes<Option<String>>,
    pub email: Option<String>,
    /// Con o senza prefisso internazionale: senza, si intende italiano.
    pub phone: Option<String>,
    pub street: Option<String>,
    pub postal_code: Option<String>,
    pub city: Option<String>,
    pub province: Option<String>,
    /// Codice ISO 3166 a due lettere; vuoto = Italia.
    pub country: Option<String>,
}

/// Il valore inviato, o quello di prima se il campo manca.
fn or<T>(sent: Sometimes<T>, old: T) -> T {
    match sent {
        Sometimes::Present(v) => v,
        Sometimes::Missing => old,
    }
}

/// I dati di una persona della famiglia: anagrafica, contatti, indirizzo e
/// consensi con lo storico. Basta l'accesso.
#[utoipa::path(get, path = "/portal/people/{person}/profile", tag = "portal", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = PortalProfile), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<PortalProfile>> {
    let person = visible(current.person_id, id).await?;
    let ward = person.relation == "ward";
    let p = models::Person::find_or_fail(id).await?;
    let can_sign = !ward
        || crate::actions::signatures::signing_guardians(id)
            .await?
            .contains(&current.person_id);
    let contact_points = models::ContactPoint::query()
        .filter(models::ContactPoint::person_id.eq(id))
        .order_by(models::ContactPoint::position)
        .order_by(models::ContactPoint::kind)
        .order_by(models::ContactPoint::value)
        .get()
        .await?
        .into_iter()
        .map(ContactPoint::from)
        .collect();
    let consents = consents_of(id, &current.tenant.default_locale).await?;
    Ok(Json(PortalProfile {
        editable: !ward || person.can_enroll,
        person,
        can_sign,
        birth_date: p.birth_date.map(crate::support::time::to_naive),
        sex: p.sex,
        tax_code: p.tax_code,
        birth_place: p.birth_place,
        birth_country: p.birth_country,
        citizenship: p.citizenship,
        email: p.email,
        phone: p.phone,
        street: p.street,
        postal_code: p.postal_code,
        city: p.city,
        province: p.province,
        country: p.country,
        contact_points,
        consents,
    }))
}

/// Anagrafica, email e telefono principali e indirizzo, per sé e per i figli che si possono
/// iscrivere. L'anagrafica si controlla come nel gestionale e i suoi campi assenti restano com'erano;
/// contatti e indirizzo si sostituiscono tutti.
#[utoipa::path(put, path = "/portal/people/{person}/profile", tag = "portal", params(("person" = Uuid, Path)),
    request_body = PortalProfileInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`person.name_required`, `person.tax_code_invalid`, `person.tax_code_mismatch`, `person.email_invalid`, `person.phone_invalid`, `person.country_invalid`"),
              (status = 409, body = ErrorBody, description = "`person.tax_code_taken`"),
              (status = 403, body = ErrorBody, description = "`portal.not_editable`"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(i): Valid<PortalProfileInput>,
) -> laravel::Result<NoContent> {
    let who = editable(current.person_id, id).await?;
    if matches!(i.tax_code, Sometimes::Present(Some(_))) {
        // la risposta dice se un codice è già di qualcuno: non lo si prova a tappeto
        crate::guard::at_most(&format!("portal-tax-code|{}", current.id), 3600, 30).await?;
    }
    let email = trim(i.email)
        .map(|e| clean_value("email", &e).map_err(|_| AppError::EmailInvalid))
        .transpose()?;
    let phone = trim(i.phone)
        .map(|p| clean_value("phone", &p).map_err(|_| AppError::PhoneInvalid))
        .transpose()?;
    let country = crate::actions::persons::country(i.country)?.unwrap_or_else(|| "IT".into());
    let long = |t: &Option<String>| t.as_ref().is_some_and(|t| t.chars().count() > 254);
    if [&i.street, &i.postal_code, &i.city, &i.province]
        .into_iter()
        .any(long)
    {
        return Err(AppError::RequestInvalid("indirizzo troppo lungo".into()).into());
    }
    let mut person = models::Person::find_or_fail(id).await?;
    // Un codice importato da verificare non blocca le altre modifiche finché non lo si tocca.
    let keep_code = i.tax_code.is_missing() && person.tax_code_status != "valid";
    let new_code = matches!(i.tax_code, Sometimes::Present(Some(_)));
    let p = validate(
        PersonInput {
            first_name: or(i.first_name, person.first_name.clone()),
            last_name: or(i.last_name, person.last_name.clone()),
            // con un codice nuovo, nascita e sesso non dati si rileggono da lì
            birth_date: match i.birth_date {
                Sometimes::Present(d) => d,
                Sometimes::Missing if new_code => None,
                Sometimes::Missing => person.birth_date,
            },
            sex: match i.sex {
                Sometimes::Present(s) => s,
                Sometimes::Missing if new_code => None,
                Sometimes::Missing => person.sex,
            },
            tax_code: if keep_code {
                None
            } else {
                or(i.tax_code, person.tax_code.clone())
            },
            birth_place: or(i.birth_place, person.birth_place.clone()),
            birth_country: or(i.birth_country, person.birth_country.clone()),
            citizenship: or(i.citizenship, person.citizenship.clone()),
            ..Default::default()
        },
        crate::tenancy::today_offline(),
    )?;
    if who.relation == "self" {
        crate::actions::portal::keeps_minority(id, person.birth_date, p.birth_date).await?;
    }
    let (tax_code, tax_code_status) = if keep_code {
        (person.tax_code.clone(), person.tax_code_status.clone())
    } else {
        (p.tax_code, "valid".to_owned())
    };
    update!(person {
        first_name: p.first_name,
        last_name: p.last_name,
        birth_date: p.birth_date,
        sex: p.sex,
        tax_code: tax_code,
        tax_code_status: tax_code_status,
        birth_place: p.birth_place,
        birth_country: p.birth_country,
        citizenship: p.citizenship,
        email: email,
        phone: phone,
        street: trim(i.street),
        postal_code: trim(i.postal_code),
        city: trim(i.city),
        province: trim(i.province).map(|p| p.to_uppercase()),
        country: country,
    })
    .await
    .map_err(tax_code_taken)?;
    Ok(NoContent)
}

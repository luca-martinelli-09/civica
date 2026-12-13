//! «I miei dati» dal portale: anagrafica, contatti, indirizzo e consensi di chi accede e dei suoi
//! figli. L'anagrafica la cambia la segreteria; contatti e indirizzo chi accede per sé e per i
//! figli che può iscrivere; i consensi li dà l'interessato che decide da sé o il tutore che firma.
//! Le modifiche finiscono nello storico (audit) con l'account.

use chrono::NaiveDate;
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::contacts::clean_value;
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
    /// Chi accede può cambiarne contatti e indirizzo: sé stesso sempre, un figlio se può iscriverlo.
    pub editable: bool,
    /// Chi accede può dare o revocare i consensi del figlio (tutore che firma); per sé sempre vero,
    /// ma finché non ha l'età per decidere da sé (`subject_decides`) il consenso lo dà un tutore.
    pub can_sign: bool,
    pub birth_date: Option<NaiveDate>,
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

/// I dati di una persona della famiglia: anagrafica (solo da leggere), contatti, indirizzo e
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

/// Email e telefono principali e indirizzo; nome, nascita e codice fiscale li cambia la
/// segreteria. Per sé e per i figli che si possono iscrivere.
#[utoipa::path(put, path = "/portal/people/{person}/profile", tag = "portal", params(("person" = Uuid, Path)),
    request_body = PortalProfileInput, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`person.email_invalid`, `person.phone_invalid`, `person.country_invalid`"),
              (status = 403, body = ErrorBody, description = "`portal.not_editable`"),
              (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(i): Valid<PortalProfileInput>,
) -> laravel::Result<NoContent> {
    editable(current.person_id, id).await?;
    let email = trim(i.email)
        .map(|e| clean_value("email", &e).map_err(|_| AppError::EmailInvalid))
        .transpose()?;
    let phone = trim(i.phone)
        .map(|p| clean_value("phone", &p).map_err(|_| AppError::PhoneInvalid))
        .transpose()?;
    let country = crate::actions::persons::country(i.country)?.unwrap_or_else(|| "IT".into());
    let mut person = models::Person::find_or_fail(id).await?;
    update!(person {
        email: email,
        phone: phone,
        street: trim(i.street),
        postal_code: trim(i.postal_code),
        city: trim(i.city),
        province: trim(i.province).map(|p| p.to_uppercase()),
        country: country,
    })
    .await?;
    Ok(NoContent)
}

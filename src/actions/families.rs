//! Le famiglie fuori dalle richieste: l'adulto che si registra (anche da una prenotazione
//! pubblica), la sua scheda ritrovata o creata, la tutela da genitore.

use laravel::db;
use laravel::model::create;
use serde_json::json;
use uuid::Uuid;

use crate::actions::persons::PersonInput;
use crate::error::AppError;
use crate::events;
use crate::models::{GuardianKind, Guardianship, Person};

/// Nome, cognome ed email controllati come nella scheda della persona.
pub(crate) fn adult(
    first_name: String,
    last_name: String,
    email: String,
) -> Result<PersonInput, AppError> {
    let input = crate::actions::persons::validate(
        PersonInput {
            first_name,
            last_name,
            email: Some(email),
            ..Default::default()
        },
        crate::tenancy::today_offline(),
    )?;
    if input.email.is_none() {
        return Err(AppError::EmailInvalid);
    }
    Ok(input)
}

/// La persona con questa email, nome e cognome; se manca nasce. Così chi la segreteria ha già in
/// anagrafica ritrova la sua scheda, e un'email di famiglia condivisa non confonde le persone.
///
/// Chi dà anche il codice fiscale è la persona con questa email e quel codice, comunque si scriva il
/// nome; nome e cognome valgono solo se la scheda non ha un codice. Mai il codice da solo: chi
/// conosce quello di un altro collegherebbe la propria email alla sua scheda. Sulla scheda nuova il
/// codice non si scrive: lo fa chi chiama, quando si fida.
pub(crate) async fn person_for(p: PersonInput, tax_code: Option<&str>) -> Result<Uuid, AppError> {
    let (email, first, last) = (p.email.as_deref(), &p.first_name, &p.last_name);
    let found = Person::query()
        .filter(db::raw!(
            "lower(email) = lower({email}) and (tax_code = {tax_code}
             or ((tax_code is null or {tax_code}::text is null)
                 and lower(first_name) = lower({first}) and lower(last_name) = lower({last})))"
        ))
        .filter(Person::deleted_at.is_null() & Person::merged_into_person_id.is_null())
        .order_by(db::raw!("coalesce(tax_code <> {tax_code}, true)"))
        .order_by(Person::created_at)
        .value(Person::id)
        .await?;
    if let Some(id) = found {
        return Ok(id);
    }
    let id = crate::actions::persons::insert(p).await?;
    events::emit("person.created", "person", id, json!({"channel": "portal"})).await?;
    Ok(id)
}

/// L'account con questa email, senza badare alle maiuscole.
pub(crate) fn email_is(email: &str) -> db::Condition {
    db::raw!("lower(email) = lower({email})").into()
}

/// Nuova tutela da genitore, con tutti i permessi.
pub(crate) async fn parent_of(guardian: Uuid, ward: Uuid) -> Result<Uuid, AppError> {
    let id = create!(Guardianship {
        guardian_id: guardian,
        ward_id: ward,
        kind: GuardianKind::Parent,
        can_view: true,
        can_enroll: true,
        can_pay: true,
        receives_communications: true,
        can_sign: true,
    })
    .await
    .map_err(|e| match crate::sql::constraint(&e) {
        Some("guardianship_active") => AppError::GuardianshipExists,
        _ => e.into(),
    })?
    .id;
    events::emit(
        "guardianship.created",
        "guardianship",
        id,
        json!({"guardian_id": guardian, "ward_id": ward, "channel": "portal"}),
    )
    .await?;
    Ok(id)
}

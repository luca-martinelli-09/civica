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

/// La scheda è di chi ha inviato questi dati? Decide il codice fiscale; se uno dei due manca, o quello
/// della scheda è ancora da verificare (importato male), nome e cognome, purché la data di nascita non
/// dica il contrario: padre e figlio possono chiamarsi allo stesso modo.
pub(crate) fn is_same_person(card: &Person, sent: &PersonInput) -> bool {
    same_tax_code(card, sent).unwrap_or_else(|| {
        let same = |a: &str, b: &str| a.trim().to_lowercase() == b.trim().to_lowercase();
        same(&card.first_name, &sent.first_name)
            && same(&card.last_name, &sent.last_name)
            && (card.birth_date.is_none()
                || sent.birth_date.is_none()
                || card.birth_date == sent.birth_date)
    })
}

/// `None` se i due codici non si possono confrontare.
fn same_tax_code(card: &Person, sent: &PersonInput) -> Option<bool> {
    let same = card.tax_code.as_ref()? == sent.tax_code.as_ref()?;
    (same || card.tax_code_status == "valid").then_some(same)
}

/// Come `person_for`, per chi scrive nome ed email senza accedere: la scheda di un socio, di chi ha
/// un accesso o un'iscrizione non si ritrova, perché chiunque potrebbe prenotare e addebitare a nome
/// suo. Nasce una scheda nuova, che la segreteria può unire.
pub(crate) async fn contact_for(sent: &PersonInput) -> Result<Uuid, AppError> {
    use crate::sql::Fetch as _;
    let found = person_for(sent).await?;
    // SQL: `exists` su tre tabelle
    let known: bool = crate::sql::query(
        "select exists (select 1 from account where person_id = $1)
             or exists (select 1 from membership where person_id = $1)
             or exists (select 1 from enrollment where person_id = $1)",
    )
    .bind(found)
    .scalar_one()
    .await?;
    if !known {
        return Ok(found);
    }
    // una scheda nata da una prenotazione precedente si riusa, invece di crearne una ogni volta
    let email = sent.email.as_deref();
    let cards = Person::query()
        .filter(db::raw!("lower(email) = lower({email})"))
        .filter(Person::deleted_at.is_null() & Person::merged_into_person_id.is_null())
        .filter(db::raw!(
            "not exists (select 1 from account a where a.person_id = person.id)
             and not exists (select 1 from membership m where m.person_id = person.id)
             and not exists (select 1 from enrollment e where e.person_id = person.id)"
        ))
        .order_by(Person::created_at)
        .get()
        .await?;
    match cards.iter().find(|c| is_same_person(c, sent)) {
        Some(card) => Ok(card.id),
        None => new_card(sent).await,
    }
}

/// La scheda con questa email che è di questa persona (`is_same_person`); se manca nasce. Così chi la
/// segreteria ha già in anagrafica ritrova la sua scheda, e un'email di famiglia condivisa non confonde
/// le persone.
///
/// Mai il codice fiscale da solo: chi conosce quello di un altro collegherebbe la propria email alla
/// sua scheda. Sulla scheda nuova vanno solo nome, cognome ed email: il resto lo scrive chi chiama,
/// quando si fida.
pub(crate) async fn person_for(sent: &PersonInput) -> Result<Uuid, AppError> {
    let email = sent.email.as_deref();
    let cards = Person::query()
        .filter(db::raw!("lower(email) = lower({email})"))
        .filter(Person::deleted_at.is_null() & Person::merged_into_person_id.is_null())
        .order_by(Person::created_at)
        .get()
        .await?;
    let found = cards
        .iter()
        .find(|c| same_tax_code(c, sent) == Some(true))
        .or_else(|| cards.iter().find(|c| is_same_person(c, sent)));
    if let Some(card) = found {
        return Ok(card.id);
    }
    new_card(sent).await
}

async fn new_card(sent: &PersonInput) -> Result<Uuid, AppError> {
    let id = crate::actions::persons::insert(PersonInput {
        first_name: sent.first_name.clone(),
        last_name: sent.last_name.clone(),
        email: sent.email.clone(),
        ..Default::default()
    })
    .await?;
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

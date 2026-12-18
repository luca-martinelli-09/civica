//! Tutori e consensi delle prenotazioni di un minore (analisi §13.3.1, come iscrizioni e domande
//! di ammissione). Dal portale chi prenota per un minore della famiglia (la persona della
//! prenotazione o un familiare che partecipa) dev'esserne un tutore che può firmare: firma la
//! prenotazione con la regola dello spazio (`BookingRules::guardian_signature_rule`) e dà i
//! consensi obbligatori dell'entità che il minore non ha ancora. Con `both` e un altro tutore la
//! prenotazione aspetta la segreteria, che raccoglie l'altra firma e poi conferma. Le firme stanno
//! in `guardian_signature`: `booking` per la persona della prenotazione, `booking_participant` per
//! un partecipante.

use laravel::db;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::actions::consents::{ConsentInput, record_act};
use crate::actions::enrollments::SignatureInput;
use crate::actions::portal::{OfferNotice, entity_notices};
use crate::actions::signatures::{self, DocumentSignatures};
use crate::error::AppError;
use crate::messages::{NewEmail, enqueue_email};
use crate::models::{Booking, BookingParticipant, Consent, Person};
use crate::sql::Fetch as _;

/// Il consenso che chi prenota dà per un minore a un'informativa obbligatoria.
#[laravel::input]
#[derive(utoipa::ToSchema)]
pub struct BookingConsent {
    pub person_id: Uuid,
    pub notice_id: Uuid,
}

/// Minorenne oggi, nel giorno italiano.
const MINOR: &str = "birth_date > (now() at time zone 'Europe/Rome')::date - interval '18 years'";

/// I minori di oggi fra le persone, nell'ordine dato.
pub(crate) async fn minors(people: &[Uuid]) -> Result<Vec<Uuid>, AppError> {
    if people.is_empty() {
        return Ok(vec![]);
    }
    let found: Vec<Uuid> = Person::query()
        .filter(Person::id.is_in(people))
        .filter(db::raw!(MINOR))
        .pluck(Person::id)
        .await?;
    Ok(people
        .iter()
        .copied()
        .filter(|p| found.contains(p))
        .collect())
}

/// Le informative obbligatorie in vigore dell'entità.
pub(crate) async fn required_notices(
    entity: Uuid,
    locale: &str,
) -> Result<Vec<OfferNotice>, AppError> {
    Ok(entity_notices(entity, locale)
        .await?
        .into_iter()
        .filter(|n| n.required)
        .collect())
}

/// Fra le informative, quelle a cui l'ultimo atto della persona è un consenso.
pub(crate) async fn given(person: Uuid, notices: &[Uuid]) -> Result<Vec<Uuid>, AppError> {
    if notices.is_empty() {
        return Ok(vec![]);
    }
    let acts = Consent::query()
        .filter(Consent::person_id.eq(person) & Consent::notice_id.is_in(notices))
        .order_by(Consent::given_on)
        .order_by(Consent::recorded_at)
        .order_by(Consent::id)
        .get()
        .await?;
    let mut out: Vec<Uuid> = vec![];
    for a in acts {
        out.retain(|n| *n != a.notice_id);
        if a.granted {
            out.push(a.notice_id);
        }
    }
    Ok(out)
}

/// Cosa resta da fare dopo i controlli: i minori che chi prenota firma e se le firme bastano.
pub(crate) struct Signing {
    pub minors: Vec<Uuid>,
    pub complete: bool,
    /// Gli altri tutori la cui firma manca, col loro minore.
    pub waiting: Vec<(Uuid, Uuid)>,
}

/// Controlla, prima di prenotare dal portale, firma e consensi di chi prenota (`guardian`) per i
/// minori fra `people`: dev'essere un loro tutore che può firmare, con la dichiarazione se la
/// regola (dello spazio o di un'informativa accettata) la chiede e c'è un altro tutore, e con i
/// consensi obbligatori che il minore non ha ancora.
pub(crate) async fn check(
    guardian: Uuid,
    entity: Uuid,
    locale: &str,
    rule: &str,
    people: &[Uuid],
    declaration: bool,
    consents: &[BookingConsent],
) -> Result<Signing, AppError> {
    let minors = minors(people).await?;
    let required = if minors.is_empty() {
        vec![]
    } else {
        required_notices(entity, locale).await?
    };
    // si risponde solo alle informative obbligatorie, per i minori della prenotazione
    if consents.iter().any(|c| {
        !minors.contains(&c.person_id) || !required.iter().any(|n| n.notice.id == c.notice_id)
    }) {
        return Err(AppError::NotFound);
    }
    let ids: Vec<Uuid> = required.iter().map(|n| n.notice.id).collect();
    let mut out = Signing {
        minors: minors.clone(),
        complete: true,
        waiting: vec![],
    };
    for minor in minors {
        let guardians = signatures::signing_guardians(minor).await?;
        if !guardians.contains(&guardian) {
            return Err(AppError::BookingGuardianRequired);
        }
        let given = given(minor, &ids).await?;
        let answered = |n: &OfferNotice| {
            consents
                .iter()
                .any(|c| c.person_id == minor && c.notice_id == n.notice.id)
        };
        if let Some(n) = required
            .iter()
            .find(|n| !given.contains(&n.notice.id) && !answered(n))
        {
            return Err(AppError::BookingConsentRequired(n.notice.title.clone()));
        }
        let declares = rule == "one_with_declaration"
            || required
                .iter()
                .any(|n| answered(n) && n.notice.guardian_signature_rule == "one_with_declaration");
        if declares && guardians.len() > 1 && !declaration {
            return Err(AppError::BookingDeclarationRequired);
        }
        if !signatures::complete(rule, &guardians, &[(guardian, declaration)]) {
            out.complete = false;
            out.waiting.extend(
                guardians
                    .into_iter()
                    .filter(|g| *g != guardian)
                    .map(|g| (minor, g)),
            );
        }
    }
    Ok(out)
}

/// Dove sta la firma per un minore della prenotazione: la prenotazione per la sua persona, la
/// riga del partecipante per gli altri.
pub(crate) async fn subject_of(b: &Booking, minor: Uuid) -> Result<(&'static str, Uuid), AppError> {
    if minor == b.person_id {
        return Ok(("booking", b.id));
    }
    let row = BookingParticipant::query()
        .filter(BookingParticipant::booking_id.eq(b.id) & BookingParticipant::person_id.eq(minor))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(("booking_participant", row.id))
}

/// Registra, dopo la prenotazione dal portale, la firma di chi prenota per ogni minore e i
/// consensi dati; agli altri tutori la cui firma manca va un'email.
pub(crate) async fn record(
    booking: Uuid,
    guardian: Uuid,
    account: Uuid,
    signing: &Signing,
    declaration: bool,
    consents: &[BookingConsent],
) -> Result<(), AppError> {
    let b = Booking::find_or_fail(booking).await?;
    for minor in &signing.minors {
        let (table, subject) = subject_of(&b, *minor).await?;
        let sig = SignatureInput {
            guardian_id: guardian,
            declaration,
        };
        signatures::record(table, subject, *minor, &sig, "online").await?;
    }
    for c in consents {
        let act = ConsentInput {
            notice_id: c.notice_id,
            granted: true,
            given_by_person_id: Some(guardian),
            declaration,
        };
        record_act(
            c.person_id,
            &act,
            "online",
            Some(account),
            &Default::default(),
        )
        .await?;
    }
    remind(&b, &signing.waiting).await
}

/// L'email agli altri tutori: la prenotazione del minore aspetta la loro firma in segreteria.
async fn remind(b: &Booking, waiting: &[(Uuid, Uuid)]) -> Result<(), AppError> {
    if waiting.is_empty() {
        return Ok(());
    }
    // SQL: nome dello spazio nella lingua dell'ente (`platform.tenant`)
    let (space, tenant, locale): (String, String, String) = crate::sql::query(
        "select coalesce(s.name_i18n ->> t.default_locale, s.name_i18n ->> 'it'), t.name, t.default_locale
         from space s join platform.tenant t on t.id = s.tenant_id where s.id = $1",
    )
    .bind(b.space_id)
    .one()
    .await?;
    for (minor, guardian) in waiting {
        let ward = Person::find_or_fail(*minor).await?;
        let Some(g) = Person::find(*guardian)
            .await?
            .filter(|g| g.deleted_at.is_none())
        else {
            continue;
        };
        let Some(email) = g.email.as_deref() else {
            continue;
        };
        enqueue_email(NewEmail {
            source: Some(("booking", b.id)),
            person_id: Some(g.id),
            recipient: email,
            template: "booking-signature-needed",
            locale: &locale,
            payload: json!({"name": g.first_name, "ward": format!("{} {}", ward.first_name, ward.last_name),
                            "space": space, "tenant": tenant}),
        })
        .await?;
    }
    Ok(())
}

/// Firme e consensi obbligatori di un minore della prenotazione, per la segreteria.
#[derive(Serialize, utoipa::ToSchema)]
pub struct MinorSigning {
    pub person_id: Uuid,
    pub name: String,
    pub signatures: DocumentSignatures,
    /// I titoli delle informative obbligatorie che il minore non ha accettato.
    pub missing_consents: Vec<String>,
}

/// Firme dei tutori e consensi dei minori della prenotazione (la persona e i partecipanti), con
/// la regola di oggi dello spazio.
pub(crate) async fn of_booking(b: &Booking, locale: &str) -> Result<Vec<MinorSigning>, AppError> {
    let participants: Vec<Uuid> = BookingParticipant::query()
        .filter(BookingParticipant::booking_id.eq(b.id))
        .order_by(BookingParticipant::created_at)
        .pluck(BookingParticipant::person_id)
        .await?;
    let people: Vec<Uuid> = std::iter::once(b.person_id).chain(participants).collect();
    let minors = minors(&people).await?;
    if minors.is_empty() {
        return Ok(vec![]);
    }
    let rule = crate::actions::bookings::rules_of(b.space_id)
        .await?
        .guardian_signature_rule;
    let entity: Uuid = db::table("space as s")
        .join(
            "section as u",
            db::col("u.tenant_id").eq(db::col("s.tenant_id"))
                & db::col("u.id").eq(db::col("s.section_id")),
        )
        .filter(db::col("s.id").eq(b.space_id))
        .value("u.legal_entity_id")
        .await?
        .ok_or(AppError::NotFound)?;
    let required = required_notices(entity, locale).await?;
    let ids: Vec<Uuid> = required.iter().map(|n| n.notice.id).collect();
    let mut out = vec![];
    for minor in minors {
        let (table, subject) = subject_of(b, minor).await?;
        let signatures = signatures::of_subject(table, subject, minor, Some(rule.clone())).await?;
        let given = given(minor, &ids).await?;
        let p = Person::find_or_fail(minor).await?;
        out.push(MinorSigning {
            person_id: minor,
            name: format!("{} {}", p.first_name, p.last_name),
            signatures,
            missing_consents: required
                .iter()
                .filter(|n| !given.contains(&n.notice.id))
                .map(|n| n.notice.title.clone())
                .collect(),
        });
    }
    Ok(out)
}

/// Una prenotazione firmata solo in parte (dal portale, quando lo spazio vuole entrambi i
/// tutori) non si conferma finché le firme non bastano.
pub(crate) async fn ensure_signed(b: &Booking, locale: &str) -> Result<(), AppError> {
    let partial = of_booking(b, locale)
        .await?
        .iter()
        .any(|m| !m.signatures.signed.is_empty() && !m.signatures.complete);
    if partial {
        return Err(AppError::BookingSignaturesMissing);
    }
    Ok(())
}

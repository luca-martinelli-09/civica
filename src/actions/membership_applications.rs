//! La domanda di ammissione, dallo sportello o dall'area personale: chi chiede, il controllo che
//! non sia già socio né abbia una domanda in attesa, le firme dei tutori di un minore.

use laravel::db::col;
use laravel::model::create;
use uuid::Uuid;

use crate::actions::enrollments::SignatureInput;
use crate::actions::memberships::Admittee;
use crate::actions::signatures;
use crate::error::AppError;
use crate::models::{Membership, MembershipApplication};

pub(crate) struct NewApplication<'a> {
    pub legal_entity_id: Uuid,
    pub who: Admittee,
    pub membership_type_id: Uuid,
    pub category: &'a str,
    /// `desk`, `paper` o `online`.
    pub channel: &'a str,
    pub account_id: Uuid,
    pub signatures: &'a [SignatureInput],
    /// I campi del socio compilati con la domanda.
    pub custom: serde_json::Map<String, serde_json::Value>,
}

/// Registra la domanda; le firme dei tutori presenti si raccolgono con lo stesso canale (lo
/// sportello per la carta), le altre si aggiungono dopo.
pub(crate) async fn submit(a: NewApplication<'_>) -> Result<Uuid, AppError> {
    let party = a.who.party_id();
    let member = Membership::query()
        .filter(Membership::legal_entity_id.eq(a.legal_entity_id) & col("party_id").eq(party))
        .filter(Membership::is_active())
        .exists()
        .await?;
    if member {
        return Err(AppError::AlreadyMember);
    }
    let waiting = MembershipApplication::query()
        .filter(
            MembershipApplication::legal_entity_id.eq(a.legal_entity_id)
                & col("party_id").eq(party),
        )
        .filter(MembershipApplication::is_pending())
        .exists()
        .await?;
    if waiting {
        return Err(AppError::ApplicationPending);
    }
    let application = create!(MembershipApplication {
        legal_entity_id: a.legal_entity_id,
        person_id: a.who.person_id,
        organization_id: a.who.organization_id,
        representative_person_id: a.who.representative_person_id,
        membership_type_id: a.membership_type_id,
        category: a.category.trim(),
        submitted_by_account_id: a.account_id,
        channel: a.channel,
        custom: serde_json::Value::Object(a.custom),
    })
    .await?;
    if !a.signatures.is_empty() {
        // firmano solo i tutori di una persona
        let ward = a.who.person_id.ok_or(AppError::MembershipInvalid)?;
        let channel = if a.channel == "online" {
            "online"
        } else {
            "desk"
        };
        for sig in a.signatures {
            signatures::record("membership_application", application.id, ward, sig, channel)
                .await?;
        }
    }
    Ok(application.id)
}

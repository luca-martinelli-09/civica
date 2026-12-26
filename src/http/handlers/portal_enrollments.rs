//! L'iscrizione online dal portale, di sé o di un figlio che si può iscrivere.

use crate::http::Valid;
use laravel::http::Created;
use uuid::Uuid;

use crate::actions::portal::{offer_notices, visible};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PortalEnroll {
    pub person_id: Uuid,
    pub offer_id: Uuid,
    #[serde(default)]
    pub choices: Vec<Uuid>,
    /// Risposte alle informative dell'entità: privacy e regolamento vanno accettati.
    #[serde(default)]
    pub consents: Vec<PortalConsent>,
    /// Il genitore dichiara che l'altro è d'accordo (quando la regola delle firme lo chiede).
    #[serde(default)]
    pub declaration: bool,
}

#[laravel::input]
#[derive(utoipa::ToSchema)]
pub struct PortalConsent {
    pub notice_id: Uuid,
    pub granted: bool,
}

/// Iscrive online sé o un figlio che si può iscrivere; per un figlio firma chi accede. Stessa
/// logica dello sportello, con le finestre d'iscrizione. Basta l'accesso.
#[utoipa::path(post, path = "/portal/enroll", tag = "portal", request_body = PortalEnroll, security(("session" = [])),
    responses((status = 201, body = crate::actions::enrollments::EnrollOutcome), (status = 404, body = ErrorBody),
              (status = 400, body = ErrorBody, description = "`enrollment.choices_invalid`, `enrollment.requirement_failed`, `enrollment.window_closed`"),
              (status = 409, body = ErrorBody, description = "`enrollment.already_enrolled`, `offer.full`, `offer.closed`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(e): Valid<PortalEnroll>,
) -> laravel::Result<Created<crate::actions::enrollments::EnrollOutcome>> {
    let person = visible(current.person_id, e.person_id).await?;
    if !person.can_enroll {
        return Err(AppError::NotFound.into());
    }
    let ward = person.relation == "ward";
    let notices = offer_notices(e.offer_id, &current.tenant.default_locale).await?;
    for o in notices.iter().filter(|o| o.required) {
        let n = &o.notice;
        // accettata, e senza una seconda risposta che la nega
        let mut answers = e.consents.iter().filter(|c| c.notice_id == n.id).peekable();
        if answers.peek().is_none() || !answers.all(|c| c.granted) {
            return Err(
                AppError::ChoicesInvalid(format!("serve l'accettazione di «{}»", n.title)).into(),
            );
        }
    }
    let mut seen = std::collections::HashSet::new();
    if !e.consents.iter().all(|c| seen.insert(c.notice_id)) {
        return Err(AppError::ChoicesInvalid("un'informativa ha due risposte".into()).into());
    }
    let signatures = if ward {
        vec![crate::actions::enrollments::SignatureInput {
            guardian_id: current.person_id,
            declaration: e.declaration,
        }]
    } else {
        vec![]
    };
    let outcome = crate::actions::enrollments::enroll(
        &current,
        e.offer_id,
        &crate::actions::enrollments::EnrollInput {
            person_id: e.person_id,
            choices: e.choices,
            participant_category: None,
            channel: "online".into(),
            signatures,
            parent_enrollment_id: None,
            transferred_from: None,
            promo_code: None,
            enrolled_on: None,
            notify: true,
        },
    )
    .await?;
    // le risposte alle informative, date online da chi accede (il genitore, per un figlio)
    for c in &e.consents {
        if !notices.iter().any(|o| o.notice.id == c.notice_id) {
            return Err(AppError::NotFound.into());
        }
        crate::actions::consents::record_act(
            e.person_id,
            &crate::actions::consents::ConsentInput {
                notice_id: c.notice_id,
                granted: c.granted,
                given_by_person_id: ward.then_some(current.person_id),
                declaration: e.declaration,
            },
            "online",
            Some(current.id),
            &Default::default(),
        )
        .await?;
    }
    Ok(Created(outcome))
}

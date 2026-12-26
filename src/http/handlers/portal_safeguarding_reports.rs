//! Segnalazioni riservate inviate dal portale: il testo è cifrato con la chiave dell'ente, e quella
//! anonima non conserva né la persona né l'account di chi scrive.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::Inject;
use serde_json::json;
use uuid::Uuid;

use laravel::model::create;

use crate::AppState;
use crate::actions::safeguarding::{REPORT_CONTEXT, officer_of};
use crate::auth::CurrentAccount;
use crate::crypto;
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
use crate::models::{LegalEntity, SafeguardingReport};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ReportInput {
    pub legal_entity_id: Uuid,
    pub body: String,
    /// Senza nome: non si conserva chi scrive.
    pub anonymous: bool,
}

/// Invia una segnalazione riservata al responsabile dell'entità, che riceve un'email senza il
/// contenuto. Basta l'accesso.
#[utoipa::path(post, path = "/portal/safeguarding-reports", tag = "safeguarding", request_body = ReportInput,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    Valid(r): Valid<ReportInput>,
) -> laravel::Result<NoContent> {
    if r.body.trim().is_empty() {
        return Err(AppError::SafeguardingInvalid("testo".into()).into());
    }
    if r.body.chars().count() > 20_000 {
        return Err(AppError::SafeguardingInvalid("testo troppo lungo".into()).into());
    }
    let Some(officer) = officer_of(r.legal_entity_id).await? else {
        return Err(AppError::SafeguardingInvalid("l'entità non ha un responsabile".into()).into());
    };
    let entity = LegalEntity::find_or_fail(r.legal_entity_id).await?.name;
    let (email, first_name) = (officer.contact(), officer.person.first_name.clone());
    let enc = crypto::encrypt(
        &state.master_key,
        current.tenant.id,
        REPORT_CONTEXT,
        r.body.trim().as_bytes(),
    )
    .await?;
    create!(SafeguardingReport {
        legal_entity_id: r.legal_entity_id,
        reporter_person_id: (!r.anonymous).then_some(current.person_id),
        body_enc: enc,
    })
    .await?;
    if let Some(email) = email {
        enqueue_email(NewEmail {
            source: None,
            person_id: Some(officer.person_id),
            recipient: &email,
            template: "safeguarding-report",
            locale: &current.tenant.default_locale,
            payload: json!({"name": first_name, "entity": entity, "tenant": current.tenant.name}),
        })
        .await?;
    }
    Ok(NoContent)
}

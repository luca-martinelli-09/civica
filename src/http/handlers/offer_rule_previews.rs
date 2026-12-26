//! Prova di una regola d'iscrizione scritta sulle ultime iscrizioni di un'offerta.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};

use serde::Serialize;
use uuid::Uuid;

use crate::actions::enrollment_rules::{check, passes, picked};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Enrollment, OfferPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct RulePreviewInput {
    pub script: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RulePreviewRow {
    pub person_name: String,
    /// Le scelte dell'iscrizione, in breve.
    pub choices: String,
    pub holds: bool,
    /// La regola non si calcola per questa iscrizione.
    pub error: Option<String>,
}

/// Prova una regola scritta, senza salvarla, sulle ultime 30 iscrizioni vive dell'offerta: chi la
/// rispetterebbe e chi no. Permesso `offer.manage`.
#[utoipa::path(post, path = "/offers/{offer}/rule-preview", tag = "offers", params(("offer" = Uuid, Path)),
    request_body = RulePreviewInput, security(("session" = [])),
    responses((status = 200, body = Vec<RulePreviewRow>), (status = 400, body = ErrorBody, description = "`offer.invalid` (con `detail`)")))]
pub async fn store(
    current: CurrentAccount,
    Params(offer): Params<Uuid>,
    Valid(input): Valid<RulePreviewInput>,
) -> laravel::Result<Json<Vec<RulePreviewRow>>> {
    let locale = &current.tenant.default_locale;
    current.authorize(OfferPolicy::manage, ()).await?;
    // la regola è codice, e la risposta dice dati di persone
    current.require(crate::permissions::RULE_SCRIPT).await?;
    current.require(crate::permissions::PERSON_READ).await?;
    current.authorize(OfferPolicy::view, &offer).await?;
    let catalog = crate::actions::conditions::catalog(locale).await?;
    check(&input.script, &catalog).map_err(AppError::OfferInvalid)?;
    let options = crate::actions::offers::options_of(locale, offer).await?;
    let enrollments = Enrollment::query()
        .filter(Enrollment::offer_id.eq(offer) & Enrollment::takes_place())
        .order_by(Enrollment::created_at.desc())
        .limit(30)
        .with(Enrollment::person)
        .get()
        .await?;
    let today = crate::tenancy::today().await?;
    let people: Vec<Uuid> = enrollments.iter().map(|e| e.person_id).collect();
    let facts = crate::actions::conditions::people_facts(&people, today).await?;
    let nobody = Default::default();
    let mut rows = vec![];
    for enrollment in enrollments {
        let person = enrollment.person_id;
        let person_name = format!(
            "{} {}",
            enrollment.person.first_name, enrollment.person.last_name
        );
        let chosen = crate::actions::enrollments::chosen_choices(enrollment.id).await?;
        let picked = picked(&options, &chosen);
        // chi è nel cestino non ha fatti: la regola si prova senza
        let facts = facts.get(&person).unwrap_or(&nobody);
        let outcome = passes(&input.script, facts, &picked);
        rows.push(RulePreviewRow {
            person_name,
            choices: picked
                .iter()
                .map(|p| match &p.parent {
                    Some(parent) => format!("{parent}: {}", p.label),
                    None => p.label.clone(),
                })
                .collect::<Vec<_>>()
                .join(", "),
            holds: outcome.as_ref().is_ok_and(|h| *h),
            error: outcome.err(),
        });
    }
    Ok(Json(rows))
}

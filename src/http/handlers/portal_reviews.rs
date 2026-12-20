//! La revisione obbligatoria nel portale: finché c'è qualcosa da rivedere, chi accede finisce
//! sulla pagina della revisione. Da rivedere: i consensi che chi accede può dare e che non ha mai
//! espresso, quelli dati a una versione precedente dell'informativa e, per sé, quelli dati solo dal
//! tutore prima dell'età per decidere da sé; le richieste della segreteria di controllare i dati,
//! se chi accede li può cambiare. La conferma registra i consensi e chiude le richieste, anche
//! senza modifiche ai dati (che si salvano prima, con gli endpoint del profilo).

use laravel::http::{Json, NoContent};
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::consents::{ActSource, ConsentInput, record_act};
use crate::actions::data_reviews;
use crate::actions::portal::{PortalPerson, family, visible};
use crate::actions::signatures::signing_guardians;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::http::handlers::person_consents::{PersonConsent, consents_of};
use crate::http::handlers::portal_consents::PortalConsentInput;

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalReviewRequest {
    pub id: Uuid,
    /// Il motivo scritto dalla segreteria.
    pub reason: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PortalReview {
    pub person: PortalPerson,
    /// Chi accede ne può cambiare i dati (sé stesso, o un figlio che può iscrivere).
    pub editable: bool,
    /// Le richieste aperte della segreteria; solo se `editable`.
    pub requests: Vec<PortalReviewRequest>,
    /// I consensi da rivedere, che chi accede può dare.
    pub consents: Vec<PersonConsent>,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PortalReviewInput {
    /// Una scelta per ogni consenso da rivedere; per i tipi obbligatori `granted` è vero.
    pub consents: Vec<PortalConsentInput>,
}

/// Il consenso va rivisto: mai espresso, dato a una versione precedente, o (per sé) dato solo dal
/// tutore quando ormai si decide da sé.
fn to_review(c: &PersonConsent, ward: bool) -> bool {
    match c.history.last() {
        None => true,
        Some(last) => last.version != c.version || (!ward && c.status == "to_confirm"),
    }
}

/// Cosa c'è da rivedere per una persona della famiglia.
async fn review_of(current: &CurrentAccount, p: PortalPerson) -> Result<PortalReview, AppError> {
    let ward = p.relation == "ward";
    let editable = !ward || p.can_enroll;
    let signs = !ward || signing_guardians(p.id).await?.contains(&current.person_id);
    let consents = if signs {
        consents_of(p.id, &current.tenant.default_locale)
            .await?
            .into_iter()
            // per sé quelli che decide da sé, per il figlio quelli del tutore
            .filter(|c| c.subject_decides != ward && to_review(c, ward))
            .collect()
    } else {
        vec![]
    };
    let requests = if editable {
        data_reviews::list(p.id)
            .await?
            .into_iter()
            .filter(|r| r.completed_at.is_none())
            .map(|r| PortalReviewRequest {
                id: r.id,
                reason: r.reason,
                created_at: r.created_at,
            })
            .collect()
    } else {
        vec![]
    };
    Ok(PortalReview {
        person: p,
        editable,
        requests,
        consents,
    })
}

/// Le persone della famiglia con qualcosa da rivedere, chi accede per primo. Vuoto: niente da
/// fare. Basta l'accesso.
#[utoipa::path(get, path = "/portal/review", tag = "portal", security(("session" = [])),
    responses((status = 200, body = Vec<PortalReview>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<PortalReview>>> {
    let mut out = vec![];
    for p in family(current.person_id).await? {
        let r = review_of(&current, p).await?;
        if !(r.requests.is_empty() && r.consents.is_empty()) {
            out.push(r);
        }
    }
    Ok(Json(out))
}

fn invalid(code: &'static str, notice: Uuid) -> AppError {
    AppError::Review {
        code,
        fields: vec![format!("consents.{notice}")],
    }
}

/// Conferma la revisione di una persona della famiglia: registra una scelta per ogni consenso da
/// rivedere (canale `online`, con l'account) e chiude le richieste aperte della segreteria. I dati
/// si salvano prima con gli endpoint del profilo; si può confermare anche senza cambiarli.
#[utoipa::path(post, path = "/portal/people/{person}/review", tag = "portal", params(("person" = Uuid, Path)),
    request_body = PortalReviewInput, security(("session" = [])),
    responses((status = 204, description = "Confermata"),
              (status = 400, body = ErrorBody,
               description = "`review.consent_missing` (manca la scelta), `review.consent_unexpected` (l'informativa non è da rivedere), `consent.required` (un tipo obbligatorio va accettato), `consent.declaration_required`; il campo è `consents.<notice_id>`"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
    Valid(input): Valid<PortalReviewInput>,
) -> laravel::Result<NoContent> {
    let p = visible(current.person_id, person).await?;
    let ward = p.relation == "ward";
    let review = review_of(&current, p).await?;
    for c in &input.consents {
        let Some(due) = review.consents.iter().find(|d| d.notice_id == c.notice_id) else {
            return Err(invalid("review.consent_unexpected", c.notice_id).into());
        };
        if due.required && !c.granted {
            return Err(invalid("consent.required", c.notice_id).into());
        }
    }
    if let Some(missing) = review
        .consents
        .iter()
        .find(|d| !input.consents.iter().any(|c| c.notice_id == d.notice_id))
    {
        return Err(invalid("review.consent_missing", missing.notice_id).into());
    }
    for c in &input.consents {
        let act = ConsentInput {
            notice_id: c.notice_id,
            granted: c.granted,
            given_by_person_id: ward.then_some(current.person_id),
            declaration: c.declaration,
        };
        record_act(
            person,
            &act,
            "online",
            Some(current.id),
            &ActSource::default(),
        )
        .await?;
    }
    if review.editable {
        data_reviews::complete(person, current.id).await?;
    }
    Ok(NoContent)
}

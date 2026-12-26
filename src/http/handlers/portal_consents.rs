//! I consensi dal portale: per sé, se si ha l'età per decidere da sé; per un figlio, come tutore che
//! può firmare. I consensi obbligatori per iscriversi qui non si revocano.

use laravel::http::NoContent;
use laravel::prelude::Params;
use uuid::Uuid;

use crate::actions::consents::{ConsentInput, age_of, decides, record_act};
use crate::actions::portal::visible;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::models;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PortalConsentInput {
    /// L'informativa in vigore.
    pub notice_id: Uuid,
    /// Falso per una revoca.
    pub granted: bool,
    /// Con la regola `one_with_declaration` e più tutori: l'altro tutore è d'accordo.
    #[serde(default)]
    pub declaration: bool,
}

/// Dà o revoca un consenso per sé o per un figlio. Il canale è `online`, con l'account.
#[utoipa::path(post, path = "/portal/people/{person}/consents", tag = "portal", params(("person" = Uuid, Path)),
    request_body = PortalConsentInput, security(("session" = [])),
    responses((status = 204, description = "Registrato"),
              (status = 400, body = ErrorBody,
               description = "`consent.not_revocable`, `consent.guardian_required`, `consent.declaration_required`, `enrollment.signature_not_allowed`, `notice.not_published`"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
    Valid(c): Valid<PortalConsentInput>,
) -> laravel::Result<NoContent> {
    let p = visible(current.person_id, person).await?;
    let notice = models::Notice::find(c.notice_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if notice.published_at.is_none() || notice.retired_at.is_some() {
        return Err(AppError::NoticeNotPublished.into());
    }
    // un minore che per questa informativa decide da sé: né dà né revoca il genitore
    if p.relation == "ward"
        && let Some(age) = age_of(person).await?.filter(|a| *a < 18)
        && decides(Some(age), notice.self_consent_age)
    {
        return Err(AppError::SignatureNotAllowed.into());
    }
    if !c.granted {
        let required = crate::actions::consent_kinds::all(&current.tenant.default_locale)
            .await?
            .iter()
            .any(|k| k.code == notice.kind && k.required);
        if required {
            return Err(AppError::ConsentNotRevocable.into());
        }
    }
    let input = ConsentInput {
        notice_id: c.notice_id,
        granted: c.granted,
        given_by_person_id: (p.relation == "ward").then_some(current.person_id),
        declaration: c.declaration,
    };
    record_act(
        person,
        &input,
        "online",
        Some(current.id),
        &Default::default(),
    )
    .await?;
    Ok(NoContent)
}

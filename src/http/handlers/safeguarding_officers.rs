//! Nomina del responsabile della protezione di un'entità.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::prelude::{Authorizable as _, Params};
use uuid::Uuid;

use laravel::db::{self, values};
use laravel::model::{create, update};

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{SafeguardingOfficer as Appointed, SafeguardingPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct OfficerInput {
    pub person_id: Uuid,
    /// Recapito per le segnalazioni; se manca, l'email della persona.
    pub contact_email: Option<String>,
    pub public: bool,
}

/// Nomina il responsabile della protezione dell'entità: chi c'era finisce oggi.
/// Permesso `safeguarding.manage`.
#[utoipa::path(put, path = "/legal-entities/{legal_entity}/safeguarding-officer", tag = "safeguarding",
    params(("legal_entity" = Uuid, Path)), request_body = OfficerInput, security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    Params(entity): Params<Uuid>,
    Valid(o): Valid<OfficerInput>,
) -> laravel::Result<NoContent> {
    let email = o
        .contact_email
        .map(|e| e.trim().to_owned())
        .filter(|e| !e.is_empty());
    if email.as_ref().is_some_and(|e| !e.contains('@')) {
        return Err(AppError::SafeguardingInvalid("recapito".into()).into());
    }
    current.authorize(SafeguardingPolicy::manage, ()).await?;
    let current_one = Appointed::query()
        .filter(Appointed::legal_entity_id.eq(entity) & Appointed::valid_to.is_null());
    let same = current_one
        .clone()
        .filter(Appointed::person_id.eq(o.person_id))
        .first()
        .await?;
    if let Some(mut same) = same {
        update!(same {
            contact_email: email,
            public: o.public,
        })
        .await?;
    } else {
        // chi gestisce le nomine non si nomina al posto di un altro: leggerebbe le sue segnalazioni
        if o.person_id == current.person_id
            && Appointed::query()
                .filter(Appointed::legal_entity_id.eq(entity))
                .exists()
                .await?
        {
            return Err(AppError::Forbidden(crate::permissions::SAFEGUARDING_MANAGE).into());
        }
        current_one
            .update_values(
                values! { valid_to: db::raw!("(now() at time zone 'Europe/Rome')::date") },
            )
            .await?;
        create!(Appointed {
            legal_entity_id: entity,
            person_id: o.person_id,
            contact_email: email,
            public: o.public,
        })
        .await?;
    }
    Ok(NoContent)
}

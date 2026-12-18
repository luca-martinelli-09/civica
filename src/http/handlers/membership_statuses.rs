//! Lo stato di un socio fissato a mano, o riportato al calcolo.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::model::update;
use laravel::prelude::Authorizable as _;

use crate::actions::memberships::set_manual;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::membership;
use crate::models::{Membership, MembershipPolicy};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ManualStatus {
    /// Stato manuale (es. `honorary`, `lapsed`); assente = torna al calcolo automatico.
    pub code: Option<String>,
    pub reason: String,
    /// Delibera, se c'è.
    pub r#ref: Option<String>,
    /// Giorno della cessazione, per gli stati che chiudono il rapporto; assente = oggi.
    #[schema(value_type = Option<NaiveDate>)]
    pub ended_on: Option<laravel::time::civil::Date>,
}

/// Fissa a mano lo stato di un socio, o lo riporta al calcolo. Uno stato che chiude il rapporto
/// (recesso, esclusione, decadenza) scrive la cessazione con la sua causale.
/// Permesso `membership.status_set`.
#[utoipa::path(put, path = "/memberships/{membership}/status", tag = "members", params(("membership" = Uuid, Path)),
    request_body = ManualStatus, security(("session" = [])),
    responses((status = 204, description = "Salvato"),
              (status = 400, body = ErrorBody, description = "`membership.invalid`: stato manuale sconosciuto o motivo mancante")))]
pub async fn update(
    current: CurrentAccount,
    mut member: Membership,
    Valid(s): Valid<ManualStatus>,
) -> laravel::Result<NoContent> {
    if s.reason.trim().is_empty() {
        return Err(AppError::MembershipInvalid.into());
    }
    current.authorize(MembershipPolicy::set_status, ()).await?;
    let id = member.id;
    match &s.code {
        None => {
            update!(member {
                status_is_manual: false,
            })
            .await?;
            let today = crate::tenancy::today().await?;
            membership::recompute(Some(id), today, s.reason.trim()).await?;
        }
        Some(code) => {
            set_manual(
                member,
                code,
                s.reason.trim(),
                s.r#ref.as_deref(),
                s.ended_on,
            )
            .await?;
        }
    }
    Ok(NoContent)
}

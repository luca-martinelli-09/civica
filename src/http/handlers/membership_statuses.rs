//! Lo stato di un socio fissato a mano, o riportato al calcolo.

use crate::http::Valid;
use laravel::http::NoContent;
use laravel::model::{create, update};
use laravel::prelude::Authorizable as _;

use crate::actions::data::memberships as data;
use crate::actions::memberships::conflict;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::membership;
use crate::models::{Membership, MembershipPolicy, MembershipStatusChange};
use crate::support::time::{from_naive, to_naive};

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

/// Fissa a mano lo stato `code` di un socio. Uno stato che chiude il rapporto (recesso,
/// esclusione, decadenza) chiede la delibera e scrive la cessazione con la sua causale.
/// Lo usa anche la decadenza in blocco (`lapsing_memberships::store`).
pub(crate) async fn set_manual(
    mut member: Membership,
    code: &str,
    reason: &str,
    decision_ref: Option<&str>,
    ended_on: Option<laravel::time::civil::Date>,
) -> Result<(), AppError> {
    let id = member.id;
    // la regola manuale del tipo di tessera, altrimenti quella generale dell'entità
    let (ends, end_reason) =
        data::manual_rule(member.legal_entity_id, code, member.membership_type_id)
            .await?
            .ok_or(AppError::MembershipInvalid)?;
    let decision_ref = decision_ref.map(str::trim).filter(|r| !r.is_empty());
    // nessun socio esce dal libro (recesso, esclusione, decadenza) senza la delibera
    if ends && decision_ref.is_none() {
        return Err(AppError::ResolutionRequired);
    }
    let old = member.status_code.clone();
    let mut change = member
        .update()
        .status_code(code.to_owned())
        .status_is_manual(true);
    if ends {
        let ended_on = match ended_on {
            Some(day) => to_naive(day),
            None => crate::tenancy::today().await?,
        };
        change = change
            .ended_on(from_naive(ended_on))
            .end_reason(end_reason)
            .end_ref(decision_ref.map(str::to_owned));
    }
    change.await.map_err(conflict)?;
    create!(MembershipStatusChange {
        membership_id: id,
        from_code: old,
        to_code: code,
        reason: reason,
        decision_ref: decision_ref.map(str::to_owned),
    })
    .await?;
    Ok(())
}

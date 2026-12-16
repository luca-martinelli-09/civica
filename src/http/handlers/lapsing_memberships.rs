//! Soci scaduti oltre la tolleranza: l'elenco proposto al consiglio per la decadenza.

use crate::http::{Query, Valid};
use laravel::http::{Json, NoContent};
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::membership_ratifications::{EntityFilter, members_where};
use crate::http::handlers::membership_statuses::set_manual;
use crate::http::handlers::memberships::Member;
use crate::models::{Membership, MembershipPolicy};

/// Soci scaduti oltre la tolleranza: lo stato calcolato non vale più come socio in regola. È
/// l'elenco proposto al consiglio; la decadenza è uno stato manuale con la delibera.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/memberships/lapsing", tag = "members", params(EntityFilter),
    security(("session" = [])), responses((status = 200, body = Vec<Member>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<EntityFilter>,
) -> laravel::Result<Json<Vec<Member>>> {
    Ok(Json(
        members_where(
            &current,
            q.legal_entity_id,
            "not m.status_is_manual and m.status_code is not null and r.counts_as_member is false",
        )
        .await?,
    ))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct Lapse {
    pub membership_ids: Vec<Uuid>,
    /// Stato manuale che chiude il rapporto (es. `lapsed`).
    pub code: String,
    pub reason: String,
    /// Delibera del consiglio.
    pub decision_ref: String,
    /// Giorno della cessazione; assente = oggi.
    #[schema(value_type = Option<NaiveDate>)]
    pub ended_on: Option<laravel::time::civil::Date>,
}

/// Registra in blocco la decadenza (o un altro stato manuale che chiude il rapporto) dei soci
/// scelti, con la delibera del consiglio: come dalla scheda del socio, uno per uno. Tutto o
/// niente: un socio senza quello stato fra le regole annulla l'operazione.
/// Permesso `membership.status_set`.
#[utoipa::path(post, path = "/memberships/lapse", tag = "members", request_body = Lapse,
    security(("session" = [])),
    responses((status = 204, description = "Registrata"),
              (status = 400, body = ErrorBody, description = "`membership.resolution_required`, `membership.invalid`: stato che non chiude il rapporto, sconosciuto o motivo mancante")))]
pub async fn store(current: CurrentAccount, Valid(l): Valid<Lapse>) -> laravel::Result<NoContent> {
    let reason = l.reason.trim();
    if reason.is_empty() {
        return Err(AppError::MembershipInvalid.into());
    }
    if l.decision_ref.trim().is_empty() {
        return Err(AppError::ResolutionRequired.into());
    }
    current.authorize(MembershipPolicy::set_status, ()).await?;
    let members = Membership::query()
        .filter(Membership::id.is_in(&l.membership_ids))
        .filter(Membership::is_active())
        .get()
        .await?;
    for member in members {
        let rule = crate::actions::data::memberships::manual_rule(
            member.legal_entity_id,
            &l.code,
            member.membership_type_id,
        )
        .await?;
        // solo gli stati che fanno uscire dal libro: per gli altri c'è la scheda del socio
        if !matches!(rule, Some((true, _))) {
            return Err(AppError::MembershipInvalid.into());
        }
        set_manual(member, &l.code, reason, Some(&l.decision_ref), l.ended_on).await?;
    }
    Ok(NoContent)
}

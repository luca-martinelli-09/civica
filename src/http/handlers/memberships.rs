//! Libro soci (analisi M3): elenco, ammissione, scheda con periodi e storico degli stati, numero
//! socio e stato fissato a mano. Il calcolo sta in `membership`.

use crate::http::Query;
use crate::http::Valid;
use chrono::Utc;
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::memberships as data;
use crate::actions::data::memberships::PaidPeriod;
pub use crate::actions::data::memberships::{MEMBER_SELECT, Member, Period};
use crate::actions::memberships::{NewMembership, admittee, conflict, insert_membership};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::membership;
use crate::models::{Membership, MembershipPolicy, MembershipStatusChange};
use crate::permissions::STRUCTURE_MANAGE;
use crate::support::time::{from_naive, to_naive, to_utc};

#[derive(Serialize, utoipa::ToSchema)]
pub struct Saved {
    pub id: Uuid,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct MembersQuery {
    #[param(nullable)]
    pub legal_entity_id: Option<Uuid>,
    /// Anche i rapporti cessati.
    #[serde(default)]
    pub include_ended: bool,
    /// Solo i rapporti di questo soggetto, o in cui rappresenta un ente (la sezione Tesseramento
    /// della scheda).
    #[param(nullable)]
    pub person_id: Option<Uuid>,
}

/// Libro soci, per numero. Permesso `person.read`.
#[utoipa::path(get, path = "/memberships", tag = "members", params(MembersQuery),
    security(("session" = [])), responses((status = 200, body = Vec<Member>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<MembersQuery>,
) -> laravel::Result<Json<Vec<Member>>> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    let rows = data::list(
        &current.tenant.default_locale,
        q.legal_entity_id,
        q.include_ended,
        q.person_id,
    )
    .await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AdmitInput {
    pub legal_entity_id: Uuid,
    /// Il socio: una persona o, se l'entità ammette enti come soci, un'organizzazione.
    pub party_id: Uuid,
    /// Chi vota e firma per l'ente: obbligatorio per un'organizzazione.
    pub representative_person_id: Option<Uuid>,
    pub membership_type_id: Uuid,
    pub category: String,
    #[schema(value_type = NaiveDate)]
    pub admitted_on: laravel::time::civil::Date,
    /// Delibera del consiglio.
    pub admission_ref: Option<String>,
}

/// Ammette un socio con il primo numero libero dell'entità. Permesso `membership.admit`.
#[utoipa::path(post, path = "/memberships", tag = "members", request_body = AdmitInput,
    security(("session" = [])),
    responses((status = 201, body = Saved),
              (status = 400, body = ErrorBody, description = "`membership.invalid`"),
              (status = 409, body = ErrorBody, description = "`membership.already_member`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(a): Valid<AdmitInput>,
) -> laravel::Result<Created<Saved>> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    let admission_ref = a
        .admission_ref
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let mode: String = data::admission_mode(a.membership_type_id)
        .await?
        .ok_or(AppError::MembershipInvalid)?;
    // con la delibera del consiglio l'ammissione si registra solo con il suo riferimento
    if mode == "board_resolution" && admission_ref.is_none() {
        return Err(AppError::ResolutionRequired.into());
    }
    let admittee = admittee(a.legal_entity_id, a.party_id, a.representative_person_id).await?;
    let id = insert_membership(&NewMembership {
        legal_entity_id: a.legal_entity_id,
        admittee,
        membership_type_id: a.membership_type_id,
        category: &a.category,
        admitted_on: to_naive(a.admitted_on),
        admission_ref,
        ratified_on: Some(to_naive(a.admitted_on)),
        application_id: None,
    })
    .await?;
    Ok(Created(Saved { id }))
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct HistoryItem {
    pub from_code: Option<String>,
    pub to_code: Option<String>,
    pub changed_at: chrono::DateTime<Utc>,
    /// Assente = calcolo automatico.
    pub by_account_id: Option<Uuid>,
    pub reason: String,
    /// Delibera, se c'è.
    #[serde(rename = "ref")]
    pub decision_ref: Option<String>,
}

impl From<MembershipStatusChange> for HistoryItem {
    fn from(c: MembershipStatusChange) -> Self {
        Self {
            from_code: c.from_code,
            to_code: c.to_code,
            changed_at: to_utc(c.changed_at),
            by_account_id: c.by_account_id,
            reason: c.reason,
            decision_ref: c.decision_ref,
        }
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct MemberDetail {
    pub member: Member,
    pub periods: Vec<PaidPeriod>,
    pub history: Vec<HistoryItem>,
    /// Può cambiare il numero socio (`structure.manage`).
    pub can_edit_number: bool,
}

/// Un socio con i periodi coperti e lo storico degli stati. Permesso `person.read`.
#[utoipa::path(get, path = "/memberships/{membership}", tag = "members", params(("membership" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = MemberDetail), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn show(
    current: CurrentAccount,
    membership: Membership,
) -> laravel::Result<Json<MemberDetail>> {
    current.authorize(MembershipPolicy::view_any, ()).await?;
    let id = membership.id;
    let locale = &current.tenant.default_locale;
    let member = data::find(locale, id).await?.ok_or(AppError::NotFound)?;
    let periods = data::paid_periods(id, locale).await?;
    let history = MembershipStatusChange::query()
        .filter(MembershipStatusChange::membership_id.eq(id))
        .order_by(MembershipStatusChange::changed_at.desc())
        .get()
        .await?
        .into_iter()
        .map(HistoryItem::from)
        .collect();
    let can_edit_number = crate::permissions::has(current.id, STRUCTURE_MANAGE).await?;
    Ok(Json(MemberDetail {
        can_edit_number,
        member,
        periods,
        history,
    }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct NumberChange {
    pub member_number: i32,
}

/// Cambia il numero socio (es. per riprendere la numerazione delle tessere di prima). Il numero
/// resta unico nell'entità; vale anche per i soci cessati, che restano nel libro. Il cambio finisce
/// nella cronologia. Permesso `structure.manage`.
#[utoipa::path(put, path = "/memberships/{membership}/number", tag = "members", params(("membership" = Uuid, Path)),
    request_body = NumberChange, security(("session" = [])),
    responses((status = 204, description = "Cambiato"), (status = 400, body = ErrorBody, description = "`membership.invalid`"),
              (status = 404, body = ErrorBody), (status = 409, body = ErrorBody, description = "`membership.number_taken`")))]
pub async fn change_number(
    current: CurrentAccount,
    mut membership: Membership,
    Valid(n): Valid<NumberChange>,
) -> laravel::Result<NoContent> {
    if !(1..=9_999_999).contains(&n.member_number) {
        return Err(AppError::MembershipInvalid.into());
    }
    current.authorize(MembershipPolicy::manage, ()).await?;
    update!(membership {
        member_number: n.member_number,
    })
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::MemberNumberTaken,
        _ => e.into(),
    })?;
    Ok(NoContent)
}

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
pub async fn set_status(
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
            // la regola manuale del tipo di tessera, altrimenti quella generale dell'entità
            let (ends, reason) =
                data::manual_rule(member.legal_entity_id, code, member.membership_type_id)
                    .await?
                    .ok_or(AppError::MembershipInvalid)?;
            // nessun socio esce dal libro (recesso, esclusione, decadenza) senza la delibera
            if ends && s.r#ref.as_deref().is_none_or(|r| r.trim().is_empty()) {
                return Err(AppError::ResolutionRequired.into());
            }
            let old = member.status_code.clone();
            let mut change = member
                .update()
                .status_code(code.clone())
                .status_is_manual(true);
            if ends {
                let ended_on = match s.ended_on {
                    Some(day) => to_naive(day),
                    None => crate::tenancy::today().await?,
                };
                change = change
                    .ended_on(from_naive(ended_on))
                    .end_reason(reason)
                    .end_ref(s.r#ref.clone());
            }
            change.await.map_err(conflict)?;
            create!(MembershipStatusChange {
                membership_id: id,
                from_code: old,
                to_code: code,
                reason: s.reason.trim(),
                decision_ref: s.r#ref.clone(),
            })
            .await?;
        }
    }
    Ok(NoContent)
}

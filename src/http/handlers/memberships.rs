//! Libro soci (analisi M3): elenco, ammissione, scheda con periodi e storico degli stati, numero
//! socio e stato fissato a mano. Il calcolo sta in `membership`.

use crate::http::Query;
use crate::http::Valid;
use chrono::Utc;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::memberships as data;
use crate::actions::data::memberships::PaidPeriod;
pub use crate::actions::data::memberships::{MEMBER_SELECT, Member, Period};
use crate::actions::memberships::{NewMembership, admittee, insert_membership};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{Membership, MembershipPolicy, MembershipStatusChange};
use crate::permissions::STRUCTURE_MANAGE;
use crate::support::time::{to_naive, to_utc};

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
    /// Numero socio da dare (es. per riprendere le tessere di prima); assente = il primo libero.
    /// Vuole anche il permesso `structure.manage`.
    pub member_number: Option<i32>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Admitted {
    pub id: Uuid,
    pub member_number: i32,
    /// Lo stato calcolato all'ammissione.
    pub status_code: Option<String>,
}

/// Ammette un socio con il primo numero libero dell'entità, o con `member_number`. Dà numero e
/// stato. Permesso `membership.admit`.
#[utoipa::path(post, path = "/memberships", tag = "members", request_body = AdmitInput,
    security(("session" = [])),
    responses((status = 201, body = Admitted),
              (status = 400, body = ErrorBody, description = "`membership.invalid`"),
              (status = 409, body = ErrorBody, description = "`membership.already_member`, `membership.number_taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(a): Valid<AdmitInput>,
) -> laravel::Result<Created<Admitted>> {
    current.authorize(MembershipPolicy::admit, ()).await?;
    if let Some(n) = a.member_number {
        if !(1..=9_999_999).contains(&n) {
            return Err(AppError::MembershipInvalid.into());
        }
        current.authorize(MembershipPolicy::manage, ()).await?;
    }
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
    let mut row = Membership::query()
        .filter(Membership::id.eq(id))
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    if let Some(n) = a.member_number {
        laravel::model::update!(row { member_number: n })
            .await
            .map_err(|e| match crate::sql::db_error(&e) {
                Some(db) if db.is_unique_violation() => AppError::MemberNumberTaken,
                _ => e.into(),
            })?;
    }
    Ok(Created(Admitted {
        id,
        member_number: row.member_number,
        status_code: row.status_code,
    }))
}

/// Toglie dal libro un socio ammesso per errore: solo se non ha periodi coperti (si eliminano
/// prima, con le loro quote); lo storico degli stati va con lui, l'eliminazione resta nell'audit.
/// Un socio vero che se ne va si fa cessare. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/memberships/{membership}", tag = "members", params(("membership" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204, description = "Eliminato"), (status = 404, body = ErrorBody, description = "`not_found`"),
              (status = 409, body = ErrorBody, description = "`membership.has_periods`")))]
pub async fn destroy(
    current: CurrentAccount,
    membership: Membership,
) -> laravel::Result<NoContent> {
    current.authorize(MembershipPolicy::manage, ()).await?;
    let periods = crate::models::MembershipPeriod::query()
        .filter(crate::models::MembershipPeriod::membership_id.eq(membership.id))
        .exists()
        .await?;
    if periods {
        return Err(AppError::MembershipHasPeriods.into());
    }
    membership.delete().await?;
    Ok(NoContent)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct HistoryItem {
    pub id: Uuid,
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
            id: c.id,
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
    /// I campi personalizzati che l'account può leggere.
    #[schema(value_type = Object)]
    pub custom: serde_json::Map<String, serde_json::Value>,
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
    let visible = crate::actions::custom_fields::visible_values(&current, "membership").await?;
    let custom = match membership.custom {
        serde_json::Value::Object(m) => {
            m.into_iter().filter(|(k, _)| visible.contains(k)).collect()
        }
        _ => serde_json::Map::new(),
    };
    Ok(Json(MemberDetail {
        custom,
        can_edit_number,
        member,
        periods,
        history,
    }))
}

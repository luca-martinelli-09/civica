//! Libro soci (analisi M3): elenco, ammissione, scheda con periodi e storico degli stati, numero
//! socio e stato fissato a mano. Il calcolo sta in `membership`.

use crate::http::Query;
use crate::http::Valid;
use crate::sql::Fetch as _;
use chrono::{NaiveDate, Utc};
use laravel::db::{self, col};
use laravel::http::{Created, Json, NoContent};
use laravel::model::{create, update};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::memberships::{NewMembership, admittee, conflict, insert_membership};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::membership;
use crate::models::{Membership, MembershipPeriod, MembershipPolicy, MembershipStatusChange};
use crate::permissions::STRUCTURE_MANAGE;
use crate::support::time::{from_naive, to_naive, to_utc};

#[derive(Serialize, utoipa::ToSchema)]
pub struct Saved {
    pub id: Uuid,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Member {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    /// Il socio: la persona, o l'ente (`organization_id`) col suo rappresentante.
    pub party_id: Uuid,
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    /// Nome della persona o dell'ente.
    pub name: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub representative_person_id: Option<Uuid>,
    pub representative_name: Option<String>,
    pub member_number: i32,
    pub category: String,
    pub membership_type_id: Option<Uuid>,
    pub type_name: Option<String>,
    pub status_code: Option<String>,
    pub status_label: Option<String>,
    pub status_is_manual: bool,
    /// Effetti dello stato.
    pub counts_as_member: bool,
    pub can_vote: bool,
    pub admitted_on: Option<NaiveDate>,
    pub admitted_year: Option<i16>,
    pub admission_ref: Option<String>,
    pub ended_on: Option<NaiveDate>,
    pub end_reason: Option<String>,
    /// Fine dell'ultimo periodo coperto dalla quota.
    pub covered_until: Option<NaiveDate>,
}

pub(crate) const MEMBER_SELECT: &str = "select m.id, m.legal_entity_id, m.party_id, m.person_id, m.organization_id,
        coalesce(nullif(concat_ws(' ', p.first_name, p.last_name), ''), o.name) as name, p.first_name, p.last_name,
        m.representative_person_id, nullif(concat_ws(' ', rp.first_name, rp.last_name), '') as representative_name,
        m.member_number,
        m.category, m.membership_type_id,
        coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name, m.status_code,
        coalesce(r.label_i18n ->> $1, r.label_i18n ->> 'it') as status_label, m.status_is_manual,
        coalesce(r.counts_as_member, false) as counts_as_member, coalesce(r.can_vote, false) as can_vote,
        m.admitted_on, m.admitted_year, m.admission_ref, m.ended_on, m.end_reason,
        (select max(ends_on) from membership_period x where x.tenant_id = m.tenant_id and x.membership_id = m.id) as covered_until
     from membership m
     left join person p on p.tenant_id = m.tenant_id and p.id = m.person_id
     left join organization o on o.tenant_id = m.tenant_id and o.id = m.organization_id
     left join person rp on rp.tenant_id = m.tenant_id and rp.id = m.representative_person_id
     left join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
     left join lateral (select * from membership_status_rule r
                        where r.tenant_id = m.tenant_id and r.legal_entity_id = m.legal_entity_id and r.code = m.status_code
                          and (r.membership_type_id is null or r.membership_type_id = m.membership_type_id)
                        order by r.membership_type_id is null limit 1) r on true";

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
    // SQL: stato dalla regola con una `lateral` (prima quella del tipo) e copertura con una sottoquery
    let rows = crate::sql::query_built(&format!(
        "{MEMBER_SELECT} where ($2::uuid is null or m.legal_entity_id = $2) and ($3 or m.ended_on is null)
           and ($4::uuid is null or m.party_id = $4 or m.representative_person_id = $4)
         order by m.legal_entity_id, m.member_number"
    ))
    .bind(&current.tenant.default_locale)
    .bind(q.legal_entity_id)
    .bind(q.include_ended)
    .bind(q.person_id)
    .all()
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
    let mode: String = db::table("membership_type")
        .filter(col("id").eq(a.membership_type_id))
        .value("admission_mode")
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

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Period {
    pub id: Uuid,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
    /// `payment`, `manual`, `import`.
    pub source: String,
}

impl From<MembershipPeriod> for Period {
    fn from(p: MembershipPeriod) -> Self {
        Self {
            id: p.id,
            starts_on: to_naive(p.starts_on),
            ends_on: to_naive(p.ends_on),
            source: p.source,
        }
    }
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

/// Un periodo coperto con la sua quota: l'addebito e l'ultimo incasso valido, se ci sono.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PaidPeriod {
    pub id: Uuid,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
    /// `payment`, `manual`, `import`.
    pub source: String,
    pub charge_id: Option<Uuid>,
    /// Importo dell'addebito; assente senza addebito (quota gratuita, a mano, importata).
    pub amount_cents: Option<i64>,
    /// Incassato sull'addebito, esclusi gli incassi annullati.
    pub paid_cents: i64,
    pub payment_id: Option<Uuid>,
    pub paid_on: Option<NaiveDate>,
    /// `cash`, `bank_transfer`, `pos`, `check`, `other`, … dell'ultimo incasso.
    pub method: Option<String>,
    /// L'iscrizione al corso che comprende la quota, quando il periodo non ha un suo addebito.
    pub enrollment_id: Option<Uuid>,
    /// Nome dell'offerta di quell'iscrizione, nella lingua dell'ente.
    pub enrollment_offer_name: Option<String>,
}

// SQL: l'incasso più recente dell'addebito con una lateral, il pagato con le ripartizioni valide
const PAID_PERIODS: &str = "select mp.id, mp.starts_on, mp.ends_on, mp.source, mp.charge_id,
        c.list_amount_cents as amount_cents,
        coalesce((select sum(pa.amount_cents) from installment i
                  join payment_allocation pa on pa.tenant_id = i.tenant_id and pa.installment_id = i.id
                  join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                  where i.charge_id = c.id and p.status not in ('failed', 'cancelled')), 0)::bigint as paid_cents,
        last.id as payment_id, last.received_on as paid_on, last.method, mp.enrollment_id,
        coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it') as enrollment_offer_name
     from membership_period mp
     left join charge c on c.tenant_id = mp.tenant_id and c.id = mp.charge_id
     left join enrollment e on e.tenant_id = mp.tenant_id and e.id = mp.enrollment_id
     left join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
     left join lateral (
        select p.id, p.received_on, p.method from installment i
        join payment_allocation pa on pa.tenant_id = i.tenant_id and pa.installment_id = i.id
        join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
        where i.charge_id = c.id and p.status not in ('failed', 'cancelled')
        order by p.received_on desc nulls last, p.id desc limit 1) last on true
     where mp.membership_id = $1
     order by mp.starts_on desc";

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
    // SQL: come nel libro soci
    let member = crate::sql::query_built(&format!("{MEMBER_SELECT} where m.id = $2"))
        .bind(&current.tenant.default_locale)
        .bind(id)
        .optional()
        .await?
        .ok_or(AppError::NotFound)?;
    let periods = crate::sql::query(PAID_PERIODS)
        .bind(id)
        .bind(&current.tenant.default_locale)
        .all()
        .await?;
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
            let (ends, reason): (bool, Option<String>) = db::table("membership_status_rule")
                .select(["ends_membership", "end_reason_code"])
                .filter(col("legal_entity_id").eq(member.legal_entity_id))
                .filter(col("code").eq(code) & col("is_manual").eq(true))
                .filter(
                    col("membership_type_id").is_null()
                        | col("membership_type_id").eq(member.membership_type_id),
                )
                .order_by(db::raw!("membership_type_id is null"))
                .first()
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

//! Le query di `http::handlers::memberships`.

use chrono::NaiveDate;
use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::models::MembershipPeriod;
use crate::sql::Fetch as _;
use crate::support::time::to_naive;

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
    /// Il canale della domanda da cui è nato il rapporto: `desk`, `paper` o `online`.
    pub application_channel: Option<String>,
    pub ended_on: Option<NaiveDate>,
    pub end_reason: Option<String>,
    /// Fine dell'ultimo periodo coperto dalla quota.
    pub covered_until: Option<NaiveDate>,
}

pub const MEMBER_SELECT: &str = "select m.id, m.legal_entity_id, m.party_id, m.person_id, m.organization_id,
        coalesce(nullif(concat_ws(' ', p.first_name, p.last_name), ''), o.name) as name, p.first_name, p.last_name,
        m.representative_person_id, nullif(concat_ws(' ', rp.first_name, rp.last_name), '') as representative_name,
        m.member_number,
        m.category, m.membership_type_id,
        coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name, m.status_code,
        coalesce(r.label_i18n ->> $1, r.label_i18n ->> 'it') as status_label, m.status_is_manual,
        coalesce(r.counts_as_member, false) as counts_as_member, coalesce(r.can_vote, false) as can_vote,
        m.admitted_on, m.admitted_year, m.admission_ref,
        (select a.channel from membership_application a
          where a.tenant_id = m.tenant_id and a.id = m.application_id) as application_channel,
        m.ended_on, m.end_reason,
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

/// Un periodo coperto con la sua quota: l'addebito e l'ultimo incasso valido, se ci sono.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PaidPeriod {
    pub id: Uuid,
    pub starts_on: NaiveDate,
    pub ends_on: NaiveDate,
    /// `payment`, `manual`, `import`.
    pub source: String,
    pub charge_id: Option<Uuid>,
    /// Importo dell'addebito, tolti gli sconti; assente senza addebito (quota gratuita, a mano, importata).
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
    /// Il motivo dell'esenzione dalla quota.
    pub exempt_reason: Option<String>,
    /// La delibera dell'esenzione.
    pub exempt_ref: Option<String>,
    /// `paid` (pagata o compresa in un corso), `due` (da pagare o non registrata), `exempt`.
    #[sqlx(default)]
    pub fee_status: String,
}

impl PaidPeriod {
    /// Lo stato della quota del periodo: esente, pagata per intero o compresa in un corso, da pagare.
    pub fn with_status(mut self) -> Self {
        let paid = self
            .amount_cents
            .is_some_and(|due| self.paid_cents >= due && self.charge_id.is_some());
        self.fee_status = if self.exempt_reason.is_some() {
            "exempt"
        } else if paid || self.enrollment_id.is_some() {
            "paid"
        } else {
            "due"
        }
        .into();
        self
    }
}

// SQL: l'incasso più recente dell'addebito con una lateral, il pagato con le ripartizioni valide
const PAID_PERIODS: &str = "select mp.id, mp.starts_on, mp.ends_on, mp.source, mp.charge_id,
        c.list_amount_cents + coalesce((select sum(a.amount_cents) from charge_adjustment a
                                          where a.tenant_id = c.tenant_id and a.charge_id = c.id), 0)::bigint as amount_cents,
        coalesce((select sum(pa.amount_cents) from installment i
                  join payment_allocation pa on pa.tenant_id = i.tenant_id and pa.installment_id = i.id
                  join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                  where i.charge_id = c.id and p.status not in ('failed', 'cancelled')), 0)::bigint as paid_cents,
        last.id as payment_id, last.received_on as paid_on, last.method, mp.enrollment_id,
        coalesce(o.name_i18n ->> $2, o.name_i18n ->> 'it') as enrollment_offer_name,
        mp.exempt_reason, mp.exempt_ref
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

/// Il libro soci, per numero: dell'entità, con i cessati, del soggetto, se chiesti.
pub async fn list(
    locale: &str,
    legal_entity_id: Option<Uuid>,
    include_ended: bool,
    person_id: Option<Uuid>,
) -> laravel::Result<Vec<Member>> {
    // SQL: stato dalla regola con una `lateral` (prima quella del tipo) e copertura con una sottoquery
    crate::sql::query_built(&format!(
        "{MEMBER_SELECT} where ($2::uuid is null or m.legal_entity_id = $2) and ($3 or m.ended_on is null)
           and ($4::uuid is null or m.party_id = $4 or m.representative_person_id = $4)
         order by m.legal_entity_id, m.member_number"
    ))
    .bind(locale)
    .bind(legal_entity_id)
    .bind(include_ended)
    .bind(person_id)
    .all()
    .await
}

/// Il modo di ammissione del tipo di tessera.
pub async fn admission_mode(membership_type_id: Uuid) -> laravel::Result<Option<String>> {
    db::table("membership_type")
        .filter(col("id").eq(membership_type_id))
        .value("admission_mode")
        .await
}

/// Un socio del libro.
pub async fn find(locale: &str, id: Uuid) -> laravel::Result<Option<Member>> {
    // SQL: come nel libro soci
    crate::sql::query_built(&format!("{MEMBER_SELECT} where m.id = $2"))
        .bind(locale)
        .bind(id)
        .optional()
        .await
}

/// I periodi coperti del socio, con la loro quota.
pub async fn paid_periods(id: Uuid, locale: &str) -> laravel::Result<Vec<PaidPeriod>> {
    let rows: Vec<PaidPeriod> = crate::sql::query(PAID_PERIODS)
        .bind(id)
        .bind(locale)
        .all()
        .await?;
    Ok(rows.into_iter().map(PaidPeriod::with_status).collect())
}

/// La regola manuale `code` del tipo di tessera, altrimenti quella generale dell'entità: se chiude
/// il rapporto e con quale causale.
pub async fn manual_rule(
    legal_entity_id: Uuid,
    code: &str,
    membership_type_id: Option<Uuid>,
) -> laravel::Result<Option<(bool, Option<String>)>> {
    db::table("membership_status_rule")
        .select(["ends_membership", "end_reason_code"])
        .filter(col("legal_entity_id").eq(legal_entity_id))
        .filter(col("code").eq(code) & col("is_manual").eq(true))
        .filter(
            col("membership_type_id").is_null() | col("membership_type_id").eq(membership_type_id),
        )
        .order_by(db::raw!("membership_type_id is null"))
        .first()
        .await
}

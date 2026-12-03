//! Proposta per il ritiro da un'iscrizione: cosa liberano le rate e il rimborso proposto.

use crate::http::Query;
use crate::sql::Fetch as _;
use chrono::NaiveDate;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::actions::credit::proposal;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::PaymentPolicy;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PreviewQuery {
    /// Data di efficacia del ritiro (predefinita oggi).
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub effective_on: Option<laravel::time::civil::Date>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct WithdrawalPreview {
    /// Già pagato sulle voci rimborsabili.
    pub paid_cents: i64,
    /// Quanto il ritiro libera sugli incassi: le rate pagate che scadono dopo la data.
    pub released_cents: i64,
    /// Rate ancora da pagare che il ritiro annulla.
    pub cancelled_cents: i64,
    /// Rimborso proposto dalla regola dell'offerta (o del tipo; predefinita il pro-rata per giorni),
    /// correggibile. Assente se la regola è pro-rata e l'offerta non ha inizio e fine.
    pub pro_rata_cents: Option<i64>,
    /// La regola usata: `none`, `pro_rata_time`.
    pub refund_mode: String,
}

/// Proposta per un ritiro, senza farlo: cosa liberano le rate e quanto sarebbe il rimborso in
/// proporzione ai giorni non goduti. Permesso `person.read`.
#[utoipa::path(get, path = "/enrollments/{enrollment}/withdrawal-preview", tag = "offers",
    params(("enrollment" = Uuid, Path), PreviewQuery), security(("session" = [])),
    responses((status = 200, body = WithdrawalPreview), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Query(q): Query<PreviewQuery>,
) -> laravel::Result<Json<WithdrawalPreview>> {
    let on = q
        .effective_on
        .map(crate::support::time::to_naive)
        .unwrap_or_else(crate::tenancy::today_offline);
    current.authorize(PaymentPolicy::view_any, ()).await?;
    // SQL: la regola di rimborso dell'offerta o del suo tipo (join e `coalesce`)
    let (starts, ends, policy): (Option<NaiveDate>, Option<NaiveDate>, Option<Value>) =
        crate::sql::query(
            "select o.starts_on, o.ends_on, coalesce(o.refund_policy, t.refund_policy)
         from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id
         where e.id = $1",
        )
        .bind(id)
        .optional()
        .await?
        .ok_or(AppError::NotFound)?;
    // SQL: somme con `filter` sull'incassato di ogni rata
    let (due, paid, released, cancelled): (i64, i64, i64, i64) = crate::sql::query(
        "select coalesce(sum(amount_cents) filter (where refundable), 0)::bigint,
                coalesce(sum(paid) filter (where refundable), 0)::bigint,
                coalesce(sum(paid) filter (where refundable and due_date > $2), 0)::bigint,
                coalesce(sum(amount_cents - paid) filter (where due_date > $2 and (paid = 0 or refundable)), 0)::bigint
         from (select i.amount_cents, i.due_date, coalesce(op.refundable, true) as refundable,
                      coalesce((select sum(pa.amount_cents) from payment_allocation pa
                                join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                                where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0) as paid
               from installment i
               join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
               left join offer_price op on op.tenant_id = c.tenant_id and op.id = c.offer_price_id
               where c.enrollment_id = $1 and c.cancelled_at is null and i.cancelled_at is null) x",
    )
    .bind(id)
    .bind(on).one()
    .await?;
    let policy = policy.unwrap_or_else(|| json!({"mode": "pro_rata_time", "unit": "day"}));
    Ok(Json(WithdrawalPreview {
        paid_cents: paid,
        released_cents: released,
        cancelled_cents: cancelled,
        pro_rata_cents: proposal(&policy, paid, due, starts.zip(ends), on),
        refund_mode: policy["mode"].as_str().unwrap_or("pro_rata_time").into(),
    }))
}

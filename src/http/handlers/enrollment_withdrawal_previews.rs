//! Proposta per il ritiro da un'iscrizione: cosa liberano le rate e il rimborso proposto.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use serde_json::json;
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
    let (starts, ends, policy) =
        crate::actions::data::enrollment_withdrawal_previews::refund_rule(id)
            .await?
            .ok_or(AppError::NotFound)?;
    let (due, paid, released, cancelled) =
        crate::actions::data::enrollment_withdrawal_previews::sums(id, on).await?;
    let policy = policy.unwrap_or_else(|| json!({"mode": "pro_rata_time", "unit": "day"}));
    Ok(Json(WithdrawalPreview {
        paid_cents: paid,
        released_cents: released,
        cancelled_cents: cancelled,
        pro_rata_cents: proposal(&policy, paid, due, starts.zip(ends), on),
        refund_mode: policy["mode"].as_str().unwrap_or("pro_rata_time").into(),
    }))
}

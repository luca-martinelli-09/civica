//! Le operazioni in blocco sullo scadenzario: avviso subito alle famiglie o rate pagate, un
//! incasso per rata col residuo. Le rate che non si possono trattare si saltano col motivo.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Inject};
use uuid::Uuid;

use crate::AppState;
use crate::actions::batch::{self, BatchOutcome};
use crate::actions::dunning::{open_installment, remind_now};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::payments::{PaymentInput, record};
use crate::models::PaymentPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct InstallmentBatch {
    pub installment_ids: Vec<Uuid>,
    /// `remind` (promemoria o sollecito subito) o `pay` (con `method` e `received_on`).
    pub action: String,
    /// Il metodo dell'incasso, come in `POST /payments` (non `credit` né `voucher`).
    #[serde(default)]
    pub method: String,
    #[serde(default)]
    #[schema(value_type = Option<chrono::NaiveDate>)]
    pub received_on: Option<laravel::time::civil::Date>,
    /// Emette la ricevuta di ogni incasso (predefinito).
    #[serde(default = "yes")]
    pub issue_receipt: bool,
}

fn yes() -> bool {
    true
}

/// Avvisa o segna pagate più rate. `remind` salta chi non ha un'email (`contact.email_invalid`);
/// `pay` registra a nome della persona della rata un incasso del residuo, e salta le rate già
/// pagate (`payment.invalid`). Permesso `payment.record`.
#[utoipa::path(post, path = "/installments/batch", tag = "money", request_body = InstallmentBatch,
    security(("session" = [])),
    responses((status = 200, body = BatchOutcome),
              (status = 400, body = ErrorBody, description = "`enrollment.bulk_invalid`, `bulk.target_empty`, `bulk.too_many`")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Valid(b): Valid<InstallmentBatch>,
) -> laravel::Result<Json<BatchOutcome>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let pay = match (b.action.as_str(), b.received_on) {
        ("remind", _) => None,
        // il credito e i voucher hanno chi paga diverso dalla persona: si registrano uno per uno
        ("pay", Some(day)) if !matches!(b.method.as_str(), "credit" | "voucher") => Some(day),
        _ => return Err(AppError::BulkInvalid.into()),
    };
    let (current, origin, b) = (&current, &origin, &b);
    let out = batch::each(&b.installment_ids, |id| async move {
        let o = open_installment(id).await?.ok_or(AppError::NotFound)?;
        let Some(day) = pay else {
            if o.left_cents <= 0 {
                return Err(AppError::PaymentInvalid("rata già pagata".into()));
            }
            let tenant = &current.tenant;
            return remind_now(&o, &tenant.name, &tenant.default_locale).await;
        };
        let p = PaymentInput {
            payer_person_id: Some(o.person_id),
            payer_organization_id: None,
            method: b.method.clone(),
            amount_cents: o.left_cents,
            received_on: day,
            note: None,
            installment_ids: vec![id],
            issue_receipt: b.issue_receipt,
        };
        record(current, &p, origin).await?;
        Ok(())
    })
    .await?;
    Ok(Json(out))
}

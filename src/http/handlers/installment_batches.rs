//! Le operazioni in blocco sullo scadenzario: avviso subito alle famiglie o rate pagate, un
//! incasso per rata col residuo. Le rate che non si possono trattare si saltano col motivo.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Inject};
use uuid::Uuid;

use crate::AppState;
use crate::actions::batch::{self, BatchOutcome};
use crate::actions::dunning::{open_installment, plan_now, remind_now};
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

/// Avvisa o segna pagate più rate. `remind` manda un'email per destinatario con tutte le sue
/// rate (anche di più persone che segue) e salta chi non ha un'email (`contact.email_invalid`);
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
    let day = match (b.action.as_str(), b.received_on) {
        ("remind", _) => {
            // un'email per destinatario con tutte le sue rate, non una per rata
            let (plan, skipped) = plan_now(&b.installment_ids).await?;
            let tenant = &current.tenant;
            remind_now(&plan, &tenant.name, &tenant.default_locale).await?;
            let done = plan.opens.iter().map(|o| o.id).collect();
            return Ok(Json(BatchOutcome { done, skipped }));
        }
        // il credito e i voucher hanno chi paga diverso dalla persona: si registrano uno per uno
        ("pay", Some(day)) if !matches!(b.method.as_str(), "credit" | "voucher") => day,
        _ => return Err(AppError::BulkInvalid.into()),
    };
    let (current, origin, b) = (&current, &origin, &b);
    let out = batch::each(&b.installment_ids, |id| async move {
        let o = open_installment(id).await?.ok_or(AppError::NotFound)?;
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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ReminderBatch {
    pub installment_ids: Vec<Uuid>,
}

/// Cosa farebbe l'avviso in blocco, senza mandare nulla.
#[derive(serde::Serialize, utoipa::ToSchema)]
pub struct ReminderBatchPreview {
    /// Le rate che si avviserebbero.
    pub installments: usize,
    /// Le persone di quelle rate.
    pub people: usize,
    /// Le email che partirebbero: una per destinatario.
    pub emails: usize,
    /// Le rate che si saltano, col motivo (`contact.email_invalid`, `payment.invalid`…).
    pub skipped: Vec<batch::SkippedItem>,
}

/// L'anteprima dell'avviso in blocco: quante rate, persone ed email, e chi si salta. Non manda né
/// registra nulla. Permesso `payment.record`.
#[utoipa::path(post, path = "/installments/batch/reminder-preview", tag = "money", request_body = ReminderBatch,
    security(("session" = [])),
    responses((status = 200, body = ReminderBatchPreview),
              (status = 400, body = ErrorBody, description = "`bulk.target_empty`, `bulk.too_many`")))]
pub async fn preview(
    current: CurrentAccount,
    Valid(b): Valid<ReminderBatch>,
) -> laravel::Result<Json<ReminderBatchPreview>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let (plan, skipped) = plan_now(&b.installment_ids).await?;
    let people: std::collections::HashSet<Uuid> = plan.opens.iter().map(|o| o.person_id).collect();
    Ok(Json(ReminderBatchPreview {
        installments: plan.opens.len(),
        people: people.len(),
        emails: plan.emails(),
        skipped,
    }))
}

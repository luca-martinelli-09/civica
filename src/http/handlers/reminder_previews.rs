//! Anteprima di promemoria e solleciti automatici.

use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::reminders::{Draft, UpcomingReminder, upcoming};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::Valid;
use crate::models::PaymentPolicy;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ReminderPreviewInput {
    /// Quanti giorni guardare oltre a oggi, fino a 31 (predefinito 7).
    pub days: Option<i64>,
    /// L'entità giuridica di `policy`.
    pub legal_entity_id: Option<Uuid>,
    /// La politica dei solleciti da provare al posto di quella salvata dell'entità.
    #[schema(value_type = Option<Object>)]
    pub policy: Option<Value>,
    /// Il tipo di documento di `reminder_days`.
    pub document_type_id: Option<Uuid>,
    /// I giorni degli avvisi da provare al posto di quelli salvati del tipo.
    pub reminder_days: Option<Vec<i32>>,
}

/// Gli avvisi che partirebbero da oggi, con le regole salvate o con quelle indicate; non manda
/// nulla. Permesso `person.read`.
#[utoipa::path(post, path = "/reminders/preview", tag = "money", request_body = ReminderPreviewInput,
    security(("session" = [])),
    responses((status = 200, body = Vec<UpcomingReminder>),
              (status = 400, body = ErrorBody, description = "`price.invalid`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(p): Valid<ReminderPreviewInput>,
) -> laravel::Result<Json<Vec<UpcomingReminder>>> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    if let Some(policy) = &p.policy {
        crate::actions::dunning::check(policy).map_err(AppError::PriceInvalid)?;
    }
    let days = p.reminder_days.as_deref().unwrap_or_default();
    if days.len() > 50 || days.iter().any(|d| !(-365..=365).contains(d)) {
        return Err(AppError::DocumentTypeInvalid.into());
    }
    let draft = Draft {
        policy: p.legal_entity_id.zip(p.policy),
        document: p.document_type_id.zip(p.reminder_days),
    };
    let days = p.days.unwrap_or(7).clamp(0, 31) as u64;
    Ok(Json(
        upcoming(days, &draft, &current.tenant.default_locale).await?,
    ))
}

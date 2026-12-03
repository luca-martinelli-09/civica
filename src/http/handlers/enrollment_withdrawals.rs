//! Ritiro di un'iscrizione, con il ripescaggio dalla lista d'attesa.

use crate::http::Valid;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};

use laravel::model::update;

use serde::Serialize;
use uuid::Uuid;

use crate::actions::enrollments::promote;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, EnrollmentPolicy};
use crate::support::time::{from_naive, to_naive};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct Withdrawal {
    pub reason: String,
    /// Data di efficacia (predefinita oggi): le rate che scadono dopo si annullano.
    #[serde(default)]
    #[schema(value_type = Option<NaiveDate>)]
    pub effective_on: Option<laravel::time::civil::Date>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct WithdrawOutcome {
    /// Iscrizioni passate dalla lista d'attesa al posto liberato.
    pub promoted: Vec<Uuid>,
    /// Iscrizioni vive agli add-on dell'iscrizione ritirata: da proporre per il ritiro.
    pub addons: Vec<Uuid>,
    /// Già pagato per le rate annullate: torna libero sugli incassi, da rimborsare o mettere a credito.
    pub released_cents: i64,
}

/// Ritira un'iscrizione e ripesca dalla lista d'attesa. Permesso `enrollment.write`.
#[utoipa::path(post, path = "/enrollments/{enrollment}/withdrawal", tag = "offers", params(("enrollment" = Uuid, Path)),
    request_body = Withdrawal, security(("session" = [])),
    responses((status = 200, body = WithdrawOutcome), (status = 404, body = ErrorBody, description = "`not_found`")))]
pub async fn store(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(w): Valid<Withdrawal>,
) -> laravel::Result<Json<WithdrawOutcome>> {
    current.authorize(EnrollmentPolicy::write, ()).await?;
    let effective_on = w
        .effective_on
        .map(to_naive)
        .unwrap_or(crate::tenancy::today().await?);
    let withdrawn = update!(models::Enrollment::query().filter(models::Enrollment::id.eq(id) & models::Enrollment::is_open()) {
        status: "withdrawn",
        withdrawn_at: laravel::now(),
        withdrawal_reason: w.reason.trim(),
        ended_on: from_naive(effective_on),
    })
    .await?;
    if withdrawn == 0 {
        return Err(AppError::NotFound.into());
    }
    let offer = models::Enrollment::find_or_fail(id).await?.offer_id;
    let released =
        crate::actions::credit::withdraw_charges(id, effective_on, w.reason.trim()).await?;
    let promoted = promote(&current, offer).await?;
    let addons = crate::actions::addons::children(id).await?;
    Ok(Json(WithdrawOutcome {
        promoted,
        addons,
        released_cents: released,
    }))
}

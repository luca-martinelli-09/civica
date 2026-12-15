//! Come si possono pagare le rate scelte nel portale.

use crate::http::Query;
use laravel::http::Json;
use uuid::Uuid;

use crate::actions::payment_methods::{PaymentOptions, of_installments};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OptionsQuery {
    /// Gli id delle rate, separati da virgola.
    pub installments: String,
}

/// I metodi attivi per le rate scelte, di chi accede o dei minori di cui può pagare, con IBAN e
/// causale per il bonifico. Basta l'accesso.
#[utoipa::path(get, path = "/portal/payment-options", tag = "portal", params(OptionsQuery), security(("session" = [])),
    responses((status = 200, body = PaymentOptions), (status = 400, body = ErrorBody, description = "`payment.invalid`"),
              (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Query(q): Query<OptionsQuery>,
) -> laravel::Result<Json<PaymentOptions>> {
    let ids = q
        .installments
        .split(',')
        .map(str::parse)
        .collect::<Result<Vec<Uuid>, _>>()
        .map_err(|_| AppError::PaymentInvalid("rate".into()))?;
    super::portal_payments::check_payable(&current, &ids).await?;
    Ok(Json(of_installments(&ids).await?))
}

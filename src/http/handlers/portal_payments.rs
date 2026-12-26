//! "Paga ora": il pagamento online delle rate della famiglia.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::Created;
use laravel::prelude::Inject;
use uuid::Uuid;

use crate::AppState;
use crate::actions::portal::family;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PortalPay {
    pub installment_ids: Vec<Uuid>,
    /// `card` o `paypal`, fra quelli di `/portal/payment-options`; senza, il primo attivo.
    #[serde(default)]
    pub method: Option<String>,
    /// La pagina del portale dove tornare dopo il pagamento (es. `/portale/prenotazioni/{id}`),
    /// con `?pagamento=ok` o `annullato`. Solo percorsi `/portale…`; senza, `/portale/pagamenti`.
    #[serde(default)]
    pub return_to: Option<String>,
}

/// Le rate sono tutte di chi accede o dei minori di cui può pagare; se no 404.
pub(super) async fn check_payable(
    current: &CurrentAccount,
    installments: &[Uuid],
) -> Result<(), AppError> {
    let payable: Vec<Uuid> = family(current.person_id)
        .await?
        .into_iter()
        .filter(|p| p.can_pay)
        .map(|p| p.id)
        .collect();
    let mine = crate::actions::data::portal_payments::count_payable(installments, &payable).await?;
    if mine as usize != installments.len() {
        return Err(AppError::NotFound);
    }
    Ok(())
}

/// Il metodo online scelto, se è attivo per queste rate; senza scelta il primo.
pub(super) async fn online_method(
    installments: &[Uuid],
    asked: Option<&str>,
) -> Result<String, AppError> {
    use crate::actions::payment_methods::{is_online, of_installments};
    of_installments(installments)
        .await?
        .methods
        .into_iter()
        .filter(|m| is_online(m))
        .find(|m| asked.is_none_or(|a| a == m))
        .ok_or_else(|| AppError::PaymentInvalid("metodo di pagamento non attivo".into()))
}

/// "Paga ora": pagamento online delle rate scelte, di chi accede o dei minori di cui può pagare.
/// Basta l'accesso.
#[utoipa::path(post, path = "/portal/pay", tag = "portal", request_body = PortalPay, security(("session" = [])),
    responses((status = 201, body = crate::actions::providers::Checkout), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Valid(p): Valid<PortalPay>,
) -> laravel::Result<Created<crate::actions::providers::Checkout>> {
    check_payable(&current, &p.installment_ids).await?;
    crate::guard::at_most(&format!("pay|{}", current.id), 600, 10).await?;
    let method = online_method(&p.installment_ids, p.method.as_deref()).await?;
    let back = crate::actions::providers::back_path(p.return_to.as_deref())?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let checkout = crate::actions::providers::start(
        &state,
        Some(current.id),
        current.person_id,
        &p.installment_ids,
        &method,
        &origin,
        &back,
        crate::actions::stripe::longest_expiry(),
    )
    .await?;
    Ok(Created(checkout))
}

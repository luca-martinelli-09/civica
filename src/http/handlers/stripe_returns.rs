//! Il ritorno da Stripe dopo il pagamento: si legge l'esito e si torna alla pagina di prima.

use crate::http::Query;
use axum::http::HeaderMap;
use axum::response::Redirect;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::stripe::StripeProvider;
use crate::tenancy::Tenant;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct StripeReturn {
    /// La sessione di pagamento, aggiunta da Stripe.
    #[serde(default)]
    pub session: String,
    /// La pagina dell'ente dove tornare.
    #[serde(default)]
    pub back: String,
}

/// Registra l'esito del pagamento e torna alla pagina con `pagamento=ok`, `attesa` (Stripe non ha
/// ancora l'esito) o `annullato`. Senza accesso: la sessione dice di quale incasso si tratta.
#[utoipa::path(get, path = "/stripe/return", tag = "public", params(StripeReturn),
    responses((status = 303, description = "Alla pagina dell'ente")))]
pub async fn show(
    state: Inject<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    Query(q): Query<StripeReturn>,
) -> laravel::Result<Redirect> {
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let provider = StripeProvider((*state).clone());
    super::paypal_returns::finish(&tenant, &provider, &q.session, &origin, &q.back).await
}

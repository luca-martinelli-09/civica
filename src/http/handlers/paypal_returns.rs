//! Il ritorno da PayPal dopo l'approvazione: si incassa l'ordine e si torna alla pagina di prima.

use crate::http::Query;
use axum::http::HeaderMap;
use axum::response::Redirect;
use laravel::prelude::Inject;

use crate::AppState;
use crate::actions::paypal::PaypalProvider;
use crate::actions::providers::{PaymentProvider, return_url, settle};
use crate::models::Payment;
use crate::tenancy::Tenant;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PaypalReturn {
    /// L'ordine, aggiunto da PayPal.
    #[serde(default)]
    pub token: String,
    /// La pagina dell'ente dove tornare.
    #[serde(default)]
    pub back: String,
}

/// Solo una pagina di questo sito, mai un altro indirizzo.
fn own_page(back: &str) -> &str {
    let ok = back.starts_with('/')
        && !back.starts_with("//")
        && !back.contains('\\')
        && !back.chars().any(char::is_control);
    if ok { back } else { "/portale/pagamenti" }
}

/// Incassa l'ordine approvato e torna alla pagina con `pagamento=ok`, `attesa` (PayPal non ha
/// ancora l'esito) o `annullato`. Senza accesso: l'ordine dice di quale incasso si tratta.
#[utoipa::path(get, path = "/paypal/return", tag = "public", params(PaypalReturn),
    responses((status = 303, description = "Alla pagina dell'ente")))]
pub async fn show(
    state: Inject<AppState>,
    tenant: Tenant,
    headers: HeaderMap,
    Query(q): Query<PaypalReturn>,
) -> laravel::Result<Redirect> {
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let provider = PaypalProvider((*state).clone());
    finish(&tenant, &provider, &q.token, &origin, &q.back).await
}

/// Chiede l'esito al provider, se non è già registrato, e rimanda alla pagina di prima.
pub(super) async fn finish(
    tenant: &Tenant,
    provider: &dyn PaymentProvider,
    reference: &str,
    origin: &str,
    back: &str,
) -> laravel::Result<Redirect> {
    let find = async || {
        Payment::query()
            .filter(Payment::provider.eq(provider.name()) & Payment::provider_ref.eq(reference))
            .first()
            .await
    };
    // anche un incasso annullato nel frattempo: se i soldi sono arrivati, vale
    if find()
        .await?
        .is_some_and(|p| ["pending", "cancelled"].contains(&p.status.as_str()))
    {
        settle(tenant, provider, reference, origin).await;
    }
    let outcome = match find().await?.map(|p| p.status).as_deref() {
        Some("succeeded") => "ok",
        Some("pending") => "attesa",
        _ => "annullato",
    };
    Ok(Redirect::to(&return_url(origin, own_page(back), outcome)))
}

#[cfg(test)]
mod tests {
    use super::own_page;

    #[test]
    fn si_torna_solo_qui() {
        assert_eq!(own_page("/prenotazione/AB?f=1"), "/prenotazione/AB?f=1");
        for bad in ["https://altro.it", "//altro.it", "/\\altro.it", "", "/a\nb"] {
            assert_eq!(own_page(bad), "/portale/pagamenti", "{bad}");
        }
    }
}

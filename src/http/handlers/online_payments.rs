//! Pagamenti online avviati dallo sportello: l'incasso in attesa e la pagina del provider.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Inject};
use uuid::Uuid;

use crate::AppState;
use crate::actions::providers::{Checkout, start};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::messages::{NewEmail, enqueue_email};
use crate::models::{PaymentPolicy, Person};
use crate::sql::Fetch as _;
use serde_json::json;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct CheckoutInput {
    pub payer_person_id: Uuid,
    pub installment_ids: Vec<Uuid>,
    /// `stripe`, `fake` (sviluppo) o `auto`: Stripe se l'entità ha un account attivo, altrimenti
    /// il provider finto se è acceso.
    pub provider: String,
    /// Manda il link per email a chi paga (notifica `payment-link`, nel registro delle email).
    #[serde(default)]
    pub send_email: bool,
}

/// Avvia un pagamento online del residuo delle rate scelte e, con `send_email`, manda il link a chi
/// paga. Permesso `payment.record`.
#[utoipa::path(post, path = "/payments/online", tag = "money", request_body = CheckoutInput,
    security(("session" = [])),
    responses((status = 201, body = Checkout), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`): anche pagamento online non attivo; `person.without_email`: con `send_email`, chi paga non ha l'email")))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Valid(c): Valid<CheckoutInput>,
) -> laravel::Result<Created<Checkout>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let back = crate::actions::providers::link_back(current.tenant.id, &c.installment_ids).await?;
    let out = start(
        &state,
        current.tenant.id,
        Some(current.id),
        c.payer_person_id,
        &c.installment_ids,
        &c.provider,
        &origin,
        &back,
        crate::actions::stripe::longest_expiry(),
    )
    .await?;
    if c.send_email {
        email_link(&current.tenant, c.payer_person_id, &c.installment_ids, &out).await?;
    }
    Ok(Created(out))
}

/// L'email col link del pagamento a chi paga, con la prenotazione come origine se è sua.
async fn email_link(
    tenant: &crate::tenancy::Tenant,
    payer: Uuid,
    installments: &[Uuid],
    out: &Checkout,
) -> Result<(), AppError> {
    let person = Person::find(payer).await?.ok_or(AppError::NotFound)?;
    let email = person.email.clone().ok_or(AppError::PersonWithoutEmail)?;
    // SQL: le descrizioni degli addebiti delle rate e la prenotazione che ne ha uno
    let (description, booking): (String, Option<Uuid>) = crate::sql::query(
        "select string_agg(distinct c.description, ', '), (array_agg(b.id) filter (where b.id is not null))[1]
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         left join booking b on b.tenant_id = c.tenant_id and b.charge_id = c.id
         where i.id = any($1)",
    )
    .bind(installments)
    .one()
    .await?;
    let amount = format!("{},{:02} €", out.amount_cents / 100, out.amount_cents % 100);
    enqueue_email(NewEmail {
        person_id: Some(person.id),
        recipient: &email,
        template: "payment-link",
        locale: &tenant.default_locale,
        payload: json!({"name": person.first_name, "amount": amount, "description": description,
                        "tenant": tenant.name, "secret_link": out.checkout_url}),
        source: booking.map(|b| ("booking", b)),
    })
    .await?;
    Ok(())
}

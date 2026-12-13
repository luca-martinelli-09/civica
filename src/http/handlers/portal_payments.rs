//! "Paga ora": il pagamento online delle rate della famiglia.

use crate::http::Valid;
use axum::http::HeaderMap;
use laravel::db::{self, col};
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
    /// La pagina del portale dove tornare dopo il pagamento (es. `/portale/prenotazioni/{id}`),
    /// con `?pagamento=ok` o `annullato`. Solo percorsi `/portale…`; senza, `/portale/pagamenti`.
    #[serde(default)]
    pub return_to: Option<String>,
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
    let payable: Vec<Uuid> = family(current.person_id)
        .await?
        .into_iter()
        .filter(|p| p.can_pay)
        .map(|p| p.id)
        .collect();
    let mine = db::table("installment as i")
        .join(
            "charge as c",
            col("c.tenant_id").eq(col("i.tenant_id")) & col("c.id").eq(col("i.charge_id")),
        )
        .filter(col("i.id").is_in(&p.installment_ids) & col("c.person_id").is_in(&payable))
        .count()
        .await?;
    if mine as usize != p.installment_ids.len() {
        return Err(AppError::NotFound.into());
    }
    let back = crate::actions::providers::back_path(p.return_to.as_deref())?;
    let origin = crate::tenancy::origin(&headers, state.secure_cookies);
    let checkout = crate::actions::providers::start(
        &state,
        current.tenant.id,
        Some(current.id),
        current.person_id,
        &p.installment_ids,
        "auto",
        &origin,
        &back,
        crate::actions::stripe::longest_expiry(),
    )
    .await?;
    Ok(Created(checkout))
}

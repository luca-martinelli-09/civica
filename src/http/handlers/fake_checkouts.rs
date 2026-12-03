//! Pagina di pagamento del provider finto (solo con `FAKE_PAYMENTS=true`).

use laravel::http::Json;
use laravel::prelude::{Inject, Params};
use serde::Serialize;

use laravel::db::{self, col};

use crate::AppState;
use crate::error::{AppError, ErrorBody};
use crate::tenancy::Tenant;

#[derive(Serialize, utoipa::ToSchema)]
pub struct FakeCheckout {
    pub amount_cents: i64,
    pub issuer: String,
    /// `pending`, `succeeded`, `failed`, `cancelled`.
    pub status: String,
}

/// Pagina di pagamento del provider finto: importo, chi incassa e stato. Solo con `FAKE_PAYMENTS=true`.
#[utoipa::path(get, path = "/public/fake-checkout/{reference}", tag = "public",
    params(("reference" = String, Path)),
    responses((status = 200, body = FakeCheckout), (status = 404, body = ErrorBody)))]
pub async fn show(
    state: Inject<AppState>,
    _tenant: Tenant,
    Params(reference): Params<String>,
) -> laravel::Result<Json<FakeCheckout>> {
    if !state.fake_payments {
        return Err(AppError::NotFound.into());
    }
    let found: Option<(i64, String, String)> = db::table("payment as p")
        .join(
            "legal_entity as e",
            col("e.tenant_id").eq(col("p.tenant_id")) & col("e.id").eq(col("p.legal_entity_id")),
        )
        .select(["p.amount_cents", "e.name", "p.status"])
        .filter(col("p.provider").eq("fake") & col("p.provider_ref").eq(reference.as_str()))
        .first()
        .await?;
    let (amount_cents, issuer, status) = found.ok_or(AppError::NotFound)?;
    Ok(Json(FakeCheckout {
        amount_cents,
        issuer,
        status,
    }))
}

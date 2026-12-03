//! Piani rate dell'ente: elenco e salvataggio. Il calcolo delle rate è in `actions::charges`.

use crate::http::Valid;
use laravel::http::{Json, NoContent};
use laravel::prelude::Authorizable as _;

use crate::actions::charges::{InstallmentPlan, plan_lines, save_plan};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::{self, PricePolicy};

/// Piani rate dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/installment-plans", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<InstallmentPlan>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<InstallmentPlan>>> {
    current.authorize(PricePolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    let rows = models::InstallmentPlan::query()
        .order_by(models::name_in(locale))
        .get()
        .await?;
    let mut out = vec![];
    for plan in rows {
        let lines = plan_lines(plan.id).await?;
        out.push(InstallmentPlan {
            name: models::localized(&plan.name_i18n, locale).unwrap_or_default(),
            code: plan.code,
            lines,
        });
    }
    Ok(Json(out))
}

/// Nuovo piano rate, o modifica di quello con lo stesso codice. Vale per gli addebiti futuri.
/// Permesso `offer.manage`.
#[utoipa::path(put, path = "/installment-plans", tag = "money", request_body = InstallmentPlan,
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`price.invalid` (con `detail`)")))]
pub async fn update(
    current: CurrentAccount,
    Valid(p): Valid<InstallmentPlan>,
) -> laravel::Result<NoContent> {
    current.authorize(PricePolicy::manage, ()).await?;
    save_plan(&current.tenant.default_locale, &p).await?;
    Ok(NoContent)
}

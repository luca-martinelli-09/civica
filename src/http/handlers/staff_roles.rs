//! I ruoli dello staff (elenco `staff_roles`, creato alla prima occorrenza).

use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use laravel::db::{self, col};

use crate::actions::staff::ensure_roles;
use crate::auth::CurrentAccount;
use crate::models::StaffPolicy;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct StaffRole {
    pub code: String,
    pub label: String,
}

/// I ruoli dello staff (elenco `staff_roles`, creato alla prima occorrenza). Permesso
/// `person.read`.
#[utoipa::path(get, path = "/staff-roles", tag = "staff", security(("session" = [])),
    responses((status = 200, body = Vec<StaffRole>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<StaffRole>>> {
    current.authorize(StaffPolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    ensure_roles(locale).await?;
    let rows = db::table("option_item as i")
        .join("option_list as l", col("l.id").eq(col("i.option_list_id")))
        .select(["i.code"])
        .add_select([
            db::raw!("coalesce(i.label_i18n ->> {locale}, i.label_i18n ->> 'it')").alias("label"),
        ])
        .filter(col("l.code").eq("staff_roles") & col("i.active").eq(true))
        .order_by("i.sort")
        .order_by("i.code")
        .get()
        .await?;
    Ok(Json(rows))
}

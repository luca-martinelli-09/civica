//! Tipi di organo e cariche dell'ente, creati alla prima occorrenza.

use crate::sql::Fetch as _;
use laravel::db;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;

use crate::actions::governance::ensure_defaults;
use crate::auth::CurrentAccount;
use crate::models::GovernancePolicy;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct BodyType {
    pub code: String,
    pub name: String,
    pub members_from: String,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OfficeRole {
    pub code: String,
    pub label: String,
    /// Ruoli del gestionale che la carica concede, fino a fine mandato.
    pub grants_roles: Vec<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct GovernanceCatalog {
    pub body_types: Vec<BodyType>,
    pub roles: Vec<OfficeRole>,
}

/// Tipi di organo e cariche dell'ente. Permesso `person.read`.
#[utoipa::path(get, path = "/governance/catalog", tag = "governance", security(("session" = [])),
    responses((status = 200, body = GovernanceCatalog)))]
pub async fn show(current: CurrentAccount) -> laravel::Result<Json<GovernanceCatalog>> {
    current.authorize(GovernancePolicy::view_any, ()).await?;
    let locale = &current.tenant.default_locale;
    ensure_defaults(locale).await?;
    let body_types = db::table("body_type")
        .select(["code"])
        .add_select([
            db::raw!("coalesce(name_i18n ->> {locale}, name_i18n ->> 'it')").alias("name"),
        ])
        .add_select(["members_from"])
        .order_by("code")
        .get()
        .await?;
    // SQL: i ruoli concessi sono un array jsonb dentro `attrs`, letto come `text[]`
    let roles = crate::sql::query(
        "select i.code, coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') as label,
                array(select jsonb_array_elements_text(coalesce(i.attrs -> 'grants_roles', '[]'))) as grants_roles
         from option_item i join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id
         where l.code = 'office_roles' and i.active order by i.sort, i.code",
    )
    .bind(locale).all()
    .await?;
    Ok(Json(GovernanceCatalog { body_types, roles }))
}

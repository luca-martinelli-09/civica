//! Le query di `http::handlers::governance_catalog`.

use laravel::db;
use serde::Serialize;

use crate::sql::Fetch as _;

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

/// I tipi di organo dell'ente, col nome nella lingua `locale`.
pub async fn body_types(locale: &str) -> laravel::Result<Vec<BodyType>> {
    db::table("body_type")
        .select(["code"])
        .add_select([
            db::raw!("coalesce(name_i18n ->> {locale}, name_i18n ->> 'it')").alias("name"),
        ])
        .add_select(["members_from"])
        .order_by("code")
        .get()
        .await
}

/// Le cariche attive dell'ente, coi ruoli che concedono.
pub async fn office_roles(locale: &str) -> laravel::Result<Vec<OfficeRole>> {
    // SQL: i ruoli concessi sono un array jsonb dentro `attrs`, letto come `text[]`
    crate::sql::query(
        "select i.code, coalesce(i.label_i18n ->> $1, i.label_i18n ->> 'it') as label,
                array(select jsonb_array_elements_text(coalesce(i.attrs -> 'grants_roles', '[]'))) as grants_roles
         from option_item i join option_list l on l.tenant_id = i.tenant_id and l.id = i.option_list_id
         where l.code = 'office_roles' and i.active order by i.sort, i.code",
    )
    .bind(locale)
    .all()
    .await
}

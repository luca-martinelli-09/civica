//! Le query di `http::handlers::structure`.

use laravel::db;
use serde::Serialize;

use crate::models;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct LegalForm {
    pub code: String,
    pub name: String,
    pub has_members: bool,
    pub can_be_ets: bool,
}

/// Le forme giuridiche della piattaforma, col nome nella lingua indicata («altro» in fondo).
pub async fn legal_forms(locale: &str) -> laravel::Result<Vec<LegalForm>> {
    db::table("platform.legal_form")
        .select(["code"])
        .add_select([models::name_in(locale).alias("name")])
        .add_select(["has_members", "can_be_ets"])
        .order_by(db::raw!("code = 'other'"))
        .order_by("name")
        .get()
        .await
}

/// I tipi di unità dell'ente (id, codice e nome nella lingua indicata), per nome.
pub async fn unit_types<T: db::FromRow>(locale: &str) -> laravel::Result<Vec<T>> {
    db::table("unit_type")
        .select(["id", "code"])
        .add_select([models::name_in(locale).alias("name")])
        .order_by("name")
        .get()
        .await
}

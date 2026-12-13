//! Le query di `http::handlers::person_labels`.

use serde::Serialize;
use uuid::Uuid;

use crate::actions::persons::{LIST_FILTER, order_by, search_words};
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AddressLabel {
    pub id: Uuid,
    pub name: String,
    pub street: String,
    /// CAP, comune e provincia.
    pub place: String,
    /// Solo fuori dall'Italia.
    pub country: Option<String>,
}

/// Le etichette di chi ha via e comune, con la ricerca e l'ordine dell'elenco delle persone.
pub async fn list(q: Option<&str>, sort: Option<&str>) -> laravel::Result<Vec<AddressLabel>> {
    // SQL: lo stesso filtro e lo stesso ordine dell'elenco e dell'esportazione (`LIST_FILTER`, `order_by`)
    crate::sql::query_built(&format!(
        "select id, concat_ws(' ', first_name, last_name) as name, street,
                concat_ws(' ', postal_code, city, '(' || province || ')') as place,
                nullif(country, 'IT') as country
         from person where {LIST_FILTER} and street is not null and city is not null order by {}",
        order_by(sort)
    ))
    .bind(search_words(q))
    .all()
    .await
}

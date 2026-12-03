//! Etichette degli indirizzi da stampare, con la ricerca e l'ordine dell'elenco delle persone.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::actions::person_io::export_logged;
use crate::actions::persons::{LIST_FILTER, order_by, search_words};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PersonPolicy;
use crate::sql::Fetch as _;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LabelsQuery {
    /// Stessa ricerca e ordine dell'elenco.
    pub q: Option<String>,
    pub sort: Option<String>,
}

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

/// Le etichette degli indirizzi da stampare, con la ricerca e l'ordine dell'elenco: chi ha via e
/// comune. Resta nel registro come un'esportazione. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/labels", tag = "persons", params(LabelsQuery), security(("session" = [])),
    responses((status = 200, body = Vec<AddressLabel>), (status = 403, body = ErrorBody)))]
pub async fn index(
    current: CurrentAccount,
    Query(query): Query<LabelsQuery>,
) -> laravel::Result<Json<Vec<AddressLabel>>> {
    current.authorize(PersonPolicy::view_any, ()).await?;
    // SQL: lo stesso filtro e lo stesso ordine dell'elenco e dell'esportazione (`LIST_FILTER`, `order_by`)
    let rows: Vec<AddressLabel> = crate::sql::query_built(&format!(
        "select id, concat_ws(' ', first_name, last_name) as name, street,
                concat_ws(' ', postal_code, city, '(' || province || ')') as place,
                nullif(country, 'IT') as country
         from person where {LIST_FILTER} and street is not null and city is not null order by {}",
        order_by(query.sort.as_deref())
    ))
    .bind(search_words(query.q.as_deref()))
    .all()
    .await?;
    export_logged(current.id, json!({"labels": rows.len(), "q": query.q})).await?;
    Ok(Json(rows))
}

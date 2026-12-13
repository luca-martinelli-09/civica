//! Etichette degli indirizzi da stampare, con la ricerca e l'ordine dell'elenco delle persone.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde_json::json;

use crate::actions::data::person_labels::AddressLabel;
use crate::actions::person_io::export_logged;
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PersonPolicy;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct LabelsQuery {
    /// Stessa ricerca e ordine dell'elenco.
    pub q: Option<String>,
    pub sort: Option<String>,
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
    let rows = crate::actions::data::person_labels::list(query.q.as_deref(), query.sort.as_deref())
        .await?;
    export_logged(current.id, json!({"labels": rows.len(), "q": query.q})).await?;
    Ok(Json(rows))
}

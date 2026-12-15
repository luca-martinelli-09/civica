//! Esportazioni in un posto solo: il catalogo degli elenchi da scaricare, l'anteprima con i
//! filtri, la ricerca, l'ordine e le colonne scelte, e il file. Il catalogo e la costruzione degli
//! elenchi sono in `actions::lists`.

use laravel::http::Json;
use serde::Serialize;

use crate::actions::lists::LISTS;
use crate::auth::CurrentAccount;
use crate::permissions::held;

#[derive(Serialize, utoipa::ToSchema)]
pub struct ListInfo {
    pub code: String,
    /// Nome in italiano; l'interfaccia lo traduce dal codice.
    pub label: String,
    pub filters: Vec<String>,
    pub required: Vec<String>,
}

/// Gli elenchi che l'account può esportare.
#[utoipa::path(get, path = "/lists", tag = "exports", security(("session" = [])),
    responses((status = 200, body = Vec<ListInfo>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<ListInfo>>> {
    if !current.tenant.backoffice {
        return Ok(Json(vec![]));
    }
    let asked: Vec<&str> = LISTS.iter().map(|l| l.permission).collect();
    let held = held(current.id, &asked).await?;
    Ok(Json(
        LISTS
            .iter()
            .filter(|l| held.iter().any(|p| p == l.permission))
            .map(|l| ListInfo {
                code: l.code.into(),
                label: l.label.into(),
                filters: l.filters.iter().map(|f| (*f).into()).collect(),
                required: l.required.iter().map(|f| (*f).into()).collect(),
            })
            .collect(),
    ))
}

//! Gli elenchi pronti delle esportazioni: ognuno è una richiesta OData già scritta
//! (`actions::lists`), con i filtri da proporre.

use laravel::http::Json;
use serde::Serialize;

use crate::actions::lists::{LISTS, ready};
use crate::actions::odata::dynamic;
use crate::auth::CurrentAccount;
use crate::permissions::held;

#[derive(Serialize, utoipa::ToSchema)]
pub struct ListInfo {
    pub code: String,
    /// Nome in italiano; l'interfaccia lo traduce dal codice.
    pub label: String,
    pub filters: Vec<String>,
    pub required: Vec<String>,
    /// La richiesta OData dell'elenco, senza i filtri da scegliere (un periodo obbligatorio è l'anno
    /// in corso): si passa a `/queries/preview` e `/queries/file`, o si modifica.
    pub q: String,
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
    let allowed: Vec<_> = LISTS
        .iter()
        .filter(|l| held.iter().any(|p| p == l.permission))
        .collect();
    if allowed.is_empty() {
        return Ok(Json(vec![]));
    }
    let fields = dynamic::load(current.id).await?;
    let today = crate::tenancy::today().await?;
    let mut out = vec![];
    for l in allowed {
        out.push(ListInfo {
            code: l.code.into(),
            label: l.label.into(),
            filters: l.filters.iter().map(|f| (*f).into()).collect(),
            required: l.required.iter().map(|f| (*f).into()).collect(),
            q: ready(l, &fields, today)?,
        });
    }
    Ok(Json(out))
}

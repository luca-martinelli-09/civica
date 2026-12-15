//! Il catalogo delle esportazioni con una richiesta OData: gli insiemi, i campi e i collegamenti.

use laravel::http::Json;
use serde::Serialize;

use crate::actions::odata::catalog::{ENTITIES, Kind};
use crate::auth::CurrentAccount;
use crate::permissions::held;

#[derive(Serialize, utoipa::ToSchema)]
pub struct QueryField {
    pub name: String,
    pub label: String,
    pub kind: Kind,
    /// I codici ammessi, se il campo ha un elenco chiuso.
    pub values: Vec<QueryCode>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct QueryCode {
    pub value: String,
    pub label: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct QueryNav {
    pub name: String,
    pub label: String,
    /// Insieme collegato.
    pub target: String,
    /// Più righe: si usa con `any`/`all`, `$count`, `aggregate`.
    pub many: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct QueryEntity {
    pub name: String,
    pub label: String,
    /// Si può usare come insieme di partenza.
    pub root: bool,
    pub fields: Vec<QueryField>,
    pub navs: Vec<QueryNav>,
}

/// Gli insiemi che l'account può esportare, con campi e collegamenti (solo verso insiemi permessi).
#[utoipa::path(get, path = "/queries/catalog", tag = "exports", security(("session" = [])),
    responses((status = 200, body = Vec<QueryEntity>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<QueryEntity>>> {
    let held = if current.tenant.backoffice {
        let asked: Vec<&str> = ENTITIES.iter().map(|e| e.permission).collect();
        held(current.id, &asked).await?
    } else {
        vec![]
    };
    let allowed: Vec<&str> = ENTITIES
        .iter()
        .filter(|e| held.iter().any(|p| p == e.permission))
        .map(|e| e.name)
        .collect();
    Ok(Json(
        ENTITIES
            .iter()
            .filter(|e| allowed.contains(&e.name))
            .map(|e| QueryEntity {
                name: e.name.into(),
                label: e.label.into(),
                root: e.root,
                fields: e
                    .fields
                    .iter()
                    .map(|f| QueryField {
                        name: f.name.into(),
                        label: f.label.into(),
                        kind: f.kind,
                        values: f
                            .values
                            .iter()
                            .map(|(value, label)| QueryCode {
                                value: (*value).into(),
                                label: (*label).into(),
                            })
                            .collect(),
                    })
                    .collect(),
                navs: e
                    .navs
                    .iter()
                    .filter(|n| allowed.contains(&n.target))
                    .map(|n| QueryNav {
                        name: n.name.into(),
                        label: n.label.into(),
                        target: n.target.into(),
                        many: n.many,
                    })
                    .collect(),
            })
            .collect(),
    ))
}

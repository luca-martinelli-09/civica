//! Il catalogo delle esportazioni con una richiesta OData: gli insiemi, i campi e i collegamenti.

use laravel::http::Json;
use serde::Serialize;

use crate::actions::odata::catalog::{Entity, Kind, OPEN, entities};
use crate::actions::odata::dynamic;
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::permissions::held;
use crate::sql::Fetch as _;

#[derive(Serialize, utoipa::ToSchema)]
pub struct QueryField {
    pub name: String,
    pub label: String,
    pub kind: Kind,
    /// I valori fra cui scegliere, se il campo ha un elenco chiuso o indica una riga dell'ente.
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

/// I campi di un insieme: quelli del catalogo, con le scelte di chi indica una riga dell'ente, e
/// quelli che decide l'ente.
async fn fields(
    e: &'static Entity,
    custom: &[dynamic::DynamicField],
) -> Result<Vec<QueryField>, AppError> {
    let mut out = vec![];
    // ogni insieme ha il suo `id` (vedi `odata::compile`)
    if e.fields.iter().all(|f| f.name != "id") {
        out.push(field("id", "Identificativo", Kind::Text, vec![]));
    }
    for f in e.fields {
        let values = if f.choices.is_empty() {
            f.values
                .iter()
                .map(|(v, l)| ((*v).to_owned(), (*l).to_owned()))
                .collect()
        } else {
            // SQL: le scelte sono testo fisso del catalogo
            crate::sql::query_built(f.choices).all().await?
        };
        out.push(field(f.name, f.label, f.kind, values));
    }
    for f in custom.iter().filter(|f| e.dynamic == Some(f.of)) {
        out.push(field(&f.name, &f.label, f.kind, f.values.clone()));
    }
    Ok(out)
}

fn field(name: &str, label: &str, kind: Kind, values: Vec<(String, String)>) -> QueryField {
    QueryField {
        name: name.into(),
        label: label.into(),
        kind,
        values: values
            .into_iter()
            .map(|(value, label)| QueryCode { value, label })
            .collect(),
    }
}

/// Gli insiemi che l'account può esportare, con campi e collegamenti (solo verso insiemi permessi).
#[utoipa::path(get, path = "/queries/catalog", tag = "exports", security(("session" = [])),
    responses((status = 200, body = Vec<QueryEntity>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<QueryEntity>>> {
    if !current.tenant.backoffice {
        return Ok(Json(vec![]));
    }
    let asked: Vec<&str> = entities().map(|e| e.permission).collect();
    let held = held(current.id, &asked).await?;
    if held.is_empty() {
        return Ok(Json(vec![]));
    }
    let allowed: Vec<&'static Entity> = entities()
        .filter(|e| e.permission == OPEN || held.iter().any(|p| p == e.permission))
        .collect();
    let custom = dynamic::load(current.id).await?;
    let mut out = vec![];
    for e in &allowed {
        out.push(QueryEntity {
            name: e.name.into(),
            label: e.label.into(),
            root: e.root,
            fields: fields(e, &custom).await?,
            navs: e
                .navs
                .iter()
                .filter(|n| allowed.iter().any(|a| a.name == n.target))
                .map(|n| QueryNav {
                    name: n.name.into(),
                    label: n.label.into(),
                    target: n.target.into(),
                    many: n.many,
                })
                .collect(),
        });
    }
    Ok(Json(out))
}

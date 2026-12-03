//! Il vocabolario valido per l'ente o per un'unità, con il livello da cui viene ogni termine.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::http::handlers::terms::TERMS;
use crate::levels::{self, Level, Origin};
use crate::models::{self, TermLabelPolicy};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ResolvedQuery {
    /// Unità di cui si vuole il vocabolario; assente = tutto l'ente.
    #[param(nullable)]
    pub section_id: Option<Uuid>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ResolvedTerm {
    pub term: String,
    /// Etichetta valida in questo ambito; assente = termine predefinito dell'interfaccia.
    pub singular: Option<String>,
    pub plural: Option<String>,
    /// Livello da cui viene l'etichetta; assente = termine predefinito.
    pub origin: Option<Origin>,
    /// L'etichetta è impostata proprio in questo ambito (si può ripristinare quella ereditata).
    pub own: bool,
}

/// Vocabolario valido per l'ente o per un'unità, con il livello da cui viene ogni termine.
/// Permesso `structure.manage`.
#[utoipa::path(get, path = "/terms/resolved", tag = "structure", params(ResolvedQuery),
    security(("session" = [])), responses((status = 200, body = Vec<ResolvedTerm>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<ResolvedQuery>,
) -> laravel::Result<Json<Vec<ResolvedTerm>>> {
    current.authorize(TermLabelPolicy::manage, ()).await?;
    let locale = &current.tenant.default_locale;
    let rows: Vec<(Option<Uuid>, String, Value)> = models::TermLabel::query()
        .filter(
            models::TermLabel::section_id.is_null()
                | models::TermLabel::section_id.eq(q.section_id),
        )
        .get()
        .await?
        .into_iter()
        .filter_map(|row| Some((row.section_id, row.term, row.labels.get(locale)?.clone())))
        .collect();
    let unit_name = match q.section_id {
        Some(id) => {
            let unit = models::Section::find(id).await?.ok_or(AppError::NotFound)?;
            models::localized(&unit.name_i18n, locale)
        }
        None => None,
    };
    let value = |section: Option<Uuid>, term: &str| {
        rows.iter()
            .find(|(s, t, _)| *s == section && t == term)
            .map(|(_, _, v)| v.clone())
    };
    let terms = TERMS
        .iter()
        .map(|&term| {
            let mut chain = vec![(
                Origin {
                    level: Level::Tenant,
                    id: None,
                    name: current.tenant.name.clone(),
                },
                value(None, term),
            )];
            if let (Some(id), Some(name)) = (q.section_id, &unit_name) {
                chain.push((
                    Origin {
                        level: Level::Unit,
                        id: Some(id),
                        name: name.clone(),
                    },
                    value(Some(id), term),
                ));
            }
            let r = levels::resolve(chain);
            let own = r.origin.as_ref().is_some_and(|o| {
                o.id == q.section_id
                    && o.level
                        == if q.section_id.is_some() {
                            Level::Unit
                        } else {
                            Level::Tenant
                        }
            });
            ResolvedTerm {
                term: term.to_owned(),
                singular: r.value.get(0).and_then(|v| v.as_str()).map(str::to_owned),
                plural: r.value.get(1).and_then(|v| v.as_str()).map(str::to_owned),
                origin: r.origin,
                own,
            }
        })
        .collect();
    Ok(Json(terms))
}

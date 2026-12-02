//! Vocabolario configurabile (analisi §15.2): etichette dei termini principali per tutto l'ente
//! o per un'unità, nella lingua dell'ente. Vuoto = vale il termine predefinito dell'interfaccia.

use crate::State;
use axum::Json;
use axum::extract::Query;
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::levels::{self, Level, Origin};
use crate::permissions::STRUCTURE_MANAGE;

pub const TERMS: &[&str] = &[
    "section",
    "offer",
    "participant",
    "staff",
    "occurrence",
    "event",
    "space",
];

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TermLabel {
    /// Assente = tutto l'ente.
    pub section_id: Option<Uuid>,
    /// `section`, `offer`, `participant`, `staff`, `occurrence`, `event`, `space`.
    pub term: String,
    pub singular: String,
    pub plural: String,
}

/// Etichette personalizzate nella lingua dell'ente. Per ogni account del back-office.
#[utoipa::path(get, path = "/terms", tag = "structure", security(("session" = [])),
    responses((status = 200, body = Vec<TermLabel>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<TermLabel>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let rows = sqlx::query_as(
        "select section_id, term, labels -> $1 ->> 0 as singular, labels -> $1 ->> 1 as plural
         from term_label where labels ? $1 order by section_id nulls first, term",
    )
    .bind(&current.tenant.default_locale)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct TermInput {
    pub section_id: Option<Uuid>,
    pub term: String,
    /// Vuoti entrambi = torna al termine ereditato.
    pub singular: String,
    pub plural: String,
}

/// Imposta o toglie l'etichetta di un termine, per l'ente o per un'unità. Permesso `structure.manage`.
#[utoipa::path(put, path = "/terms", tag = "structure", request_body = TermInput, security(("session" = [])),
    responses((status = 204, description = "Salvata"),
              (status = 400, body = ErrorBody, description = "`term.unknown`, `structure.name_required`"),
              (status = 404, body = ErrorBody, description = "`not_found`: unità inesistente")))]
pub async fn set(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(t): Json<TermInput>,
) -> Result<StatusCode, AppError> {
    if !TERMS.contains(&t.term.as_str()) {
        return Err(AppError::TermUnknown);
    }
    let level = if t.section_id.is_some() {
        Level::Unit
    } else {
        Level::Tenant
    };
    levels::allowed("vocabulary", level)?;
    let (singular, plural) = (t.singular.trim(), t.plural.trim());
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let locale = &current.tenant.default_locale;
    if singular.is_empty() && plural.is_empty() {
        // le altre lingue restano; se non ne restano, la riga sparisce
        sqlx::query(
            "update term_label set labels = labels - $3
             where section_id is not distinct from $1 and term = $2",
        )
        .bind(t.section_id)
        .bind(&t.term)
        .bind(locale)
        .execute(&mut *tx)
        .await?;
        sqlx::query("delete from term_label where labels = '{}'")
            .execute(&mut *tx)
            .await?;
    } else {
        if singular.is_empty() || plural.is_empty() {
            return Err(AppError::NameRequired);
        }
        sqlx::query(
            "insert into term_label (section_id, term, labels) values ($1, $2, jsonb_build_object($3::text, jsonb_build_array($4::text, $5::text)))
             on conflict (tenant_id, section_id, term)
             do update set labels = term_label.labels || excluded.labels",
        )
        .bind(t.section_id)
        .bind(&t.term)
        .bind(locale)
        .bind(singular)
        .bind(plural)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(db) if db.is_foreign_key_violation() => AppError::NotFound,
            _ => e.into(),
        })?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct ResolvedQuery {
    /// Unità di cui si vuole il vocabolario; assente = tutto l'ente.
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
pub async fn resolved(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<ResolvedQuery>,
) -> Result<Json<Vec<ResolvedTerm>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, STRUCTURE_MANAGE).await?;
    let locale = &current.tenant.default_locale;
    let rows: Vec<(Option<Uuid>, String, serde_json::Value)> = sqlx::query_as(
        "select section_id, term, labels -> $1 from term_label
         where labels ? $1 and (section_id is null or section_id = $2)",
    )
    .bind(locale)
    .bind(q.section_id)
    .fetch_all(&mut *tx)
    .await?;
    let unit_name: Option<String> = match q.section_id {
        Some(id) => Some(
            sqlx::query_scalar(
                "select coalesce(name_i18n ->> $2, name_i18n ->> 'it') from section where id = $1",
            )
            .bind(id)
            .bind(locale)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(AppError::NotFound)?,
        ),
        None => None,
    };
    tx.commit().await?;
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

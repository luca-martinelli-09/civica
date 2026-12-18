//! Le informative pubbliche dell'ente: la versione in vigore o una precedente, con l'elenco di
//! tutte le versioni pubblicate. Pubbliche, senza accesso.

use crate::http::Query;
use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;

use crate::actions::data::notice_pages::{PublicNoticeVersion, versions};
use crate::error::{AppError, ErrorBody};
use crate::models;

#[derive(Serialize, utoipa::ToSchema)]
pub struct PublicNotice {
    pub slug: String,
    /// L'entità che la pubblica.
    pub entity: String,
    pub version: String,
    pub locale: String,
    pub title: String,
    /// In HTML sicuro.
    #[serde(serialize_with = "crate::rich_text::serialize")]
    pub body: String,
    pub published_at: DateTime<Utc>,
    /// Assente per la versione in vigore.
    pub retired_at: Option<DateTime<Utc>>,
    /// Tutte le versioni pubblicate in ogni lingua, la più recente prima.
    pub versions: Vec<PublicNoticeVersion>,
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PublicNoticeQuery {
    /// Predefinita la versione in vigore.
    #[param(nullable)]
    pub version: Option<String>,
    /// Predefinita la lingua dell'ente, se la versione c'è in quella lingua.
    #[param(nullable)]
    pub locale: Option<String>,
}

/// Un'informativa pubblica: la versione chiesta (predefinita quella in vigore) con l'elenco di tutte
/// le versioni pubblicate. Le bozze non si vedono. Pubblica, senza accesso.
#[utoipa::path(get, path = "/public/notices/{slug}", tag = "public",
    params(("slug" = String, Path), PublicNoticeQuery),
    responses((status = 200, body = PublicNotice), (status = 404, body = ErrorBody)))]
pub async fn show(
    tenant: crate::tenancy::Tenant,
    Params(slug): Params<String>,
    Query(q): Query<PublicNoticeQuery>,
) -> laravel::Result<Json<PublicNotice>> {
    let (entity, versions) = versions(&slug).await?.ok_or(AppError::NotFound)?;
    // la versione chiesta, altrimenti quella in vigore, altrimenti la più recente (tipo archiviato)
    let target = q.version.clone().or_else(|| {
        versions
            .iter()
            .find(|n| n.retired_at.is_none())
            .or(versions.first())
            .map(|n| n.version.clone())
    });
    let chosen: Vec<&PublicNoticeVersion> = versions
        .iter()
        .filter(|n| target.as_ref() == Some(&n.version))
        .collect();
    let locale = q.locale.as_deref().unwrap_or(&tenant.default_locale);
    let pick = chosen
        .iter()
        .find(|n| n.locale == locale)
        .or_else(|| chosen.iter().find(|n| n.locale == tenant.default_locale))
        .or(chosen.first())
        .ok_or(AppError::NotFound)?;
    let n = models::Notice::find_or_fail(pick.id).await?;
    Ok(Json(PublicNotice {
        slug,
        entity,
        version: n.version,
        locale: n.locale,
        title: n.title,
        body: n.body,
        published_at: pick.published_at,
        retired_at: pick.retired_at,
        versions,
    }))
}

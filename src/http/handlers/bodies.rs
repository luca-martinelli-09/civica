//! Organi dell'ente con le cariche in corso e lo storico; la pubblicazione nella pagina trasparenza.

use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::http::{Json, NoContent};
use laravel::model::update;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::governance::{OFFICES, Office, ensure_defaults};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::http::handlers::structure::Saved;
use crate::models::{self, GovernancePolicy};

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Body {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub body_type: String,
    pub legal_entity_id: Uuid,
    /// Nella pagina trasparenza pubblica.
    pub published: bool,
    /// Cariche in corso.
    #[sqlx(json)]
    pub offices: Vec<Office>,
    /// Cariche finite, dalla più recente: lo storico dell'organo.
    #[sqlx(json)]
    pub past_offices: Vec<Office>,
}

/// Gli organi con le cariche in corso. Permesso `person.read`.
#[utoipa::path(get, path = "/bodies", tag = "governance", security(("session" = [])),
    responses((status = 200, body = Vec<Body>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<Body>>> {
    current.authorize(GovernancePolicy::view_any, ()).await?;
    // SQL: le cariche di ogni organo in `jsonb_agg`
    let rows = crate::sql::query_built(&format!(
        "select b.id, b.code, coalesce(b.name_i18n ->> $1, b.name_i18n ->> 'it') as name, t.code as body_type,
                b.legal_entity_id, b.published,
                coalesce((select jsonb_agg(to_jsonb(x) order by x.starts_on) from ({OFFICES}
                          where o.body_id = b.id and (o.ended_on is null or o.ended_on > (now() at time zone 'Europe/Rome')::date)) x), '[]') as offices,
                coalesce((select jsonb_agg(to_jsonb(x) order by x.ended_on desc, x.starts_on desc) from ({OFFICES}
                          where o.body_id = b.id and o.ended_on <= (now() at time zone 'Europe/Rome')::date) x), '[]') as past_offices
         from body b join body_type t on t.tenant_id = b.tenant_id and t.id = b.body_type_id
         order by t.code, name"
    ))
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(rows))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BodyInput {
    pub code: String,
    pub name: String,
    pub body_type: String,
    pub legal_entity_id: Uuid,
}

/// Crea o aggiorna un organo per codice. Permesso `governance.manage`.
#[utoipa::path(put, path = "/bodies", tag = "governance", request_body = BodyInput, security(("session" = [])),
    responses((status = 200, body = Saved), (status = 400, body = ErrorBody, description = "`governance.invalid`")))]
pub async fn upsert(
    current: CurrentAccount,
    Valid(b): Valid<BodyInput>,
) -> laravel::Result<Json<Saved>> {
    if b.name.trim().is_empty() {
        return Err(AppError::GovernanceInvalid("nome dell'organo".into()).into());
    }
    current.authorize(GovernancePolicy::manage, ()).await?;
    let locale = &current.tenant.default_locale;
    ensure_defaults(locale).await?;
    // SQL: upsert da un `insert … select` del tipo, che fonde il nome nel jsonb delle altre lingue
    let id: Uuid = crate::sql::query(
        "insert into body (code, legal_entity_id, body_type_id, name_i18n)
         select $1, $2, t.id, jsonb_build_object($3::text, $4::text) from body_type t where t.code = $5
         on conflict (tenant_id, code) do update
         set legal_entity_id = excluded.legal_entity_id, body_type_id = excluded.body_type_id,
             name_i18n = body.name_i18n || excluded.name_i18n
         returning id",
    )
    .bind(&b.code)
    .bind(b.legal_entity_id)
    .bind(locale)
    .bind(b.name.trim())
    .bind(&b.body_type).scalar_optional()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_check_violation() => AppError::GovernanceInvalid("codice dell'organo".into()),
        _ => e.into(),
    })?
    .ok_or_else(|| AppError::GovernanceInvalid(format!("tipo di organo {} sconosciuto", b.body_type)))?;
    Ok(Json(Saved { id }))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct BodyPublished {
    pub published: bool,
}

/// Mostra o toglie l'organo, con le sue cariche e i compensi, nella pagina trasparenza.
/// Permesso `governance.manage`.
#[utoipa::path(put, path = "/bodies/{body}/published", tag = "governance", params(("body" = Uuid, Path)),
    request_body = BodyPublished, security(("session" = [])),
    responses((status = 204), (status = 404, body = ErrorBody)))]
pub async fn update_published(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
    Valid(p): Valid<BodyPublished>,
) -> laravel::Result<NoContent> {
    current.authorize(GovernancePolicy::manage, ()).await?;
    let done = update!(models::Body::query().filter(models::Body::id.eq(id)) {
        published: p.published,
    })
    .await?;
    if done == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(NoContent)
}

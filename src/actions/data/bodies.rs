//! Le query di `http::handlers::bodies`.

use serde::Serialize;
use uuid::Uuid;

use crate::actions::governance::{OFFICES, Office};
use crate::error::AppError;
use crate::sql::Fetch as _;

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

/// Gli organi con le cariche in corso e quelle finite, il nome nella lingua data.
pub async fn list(locale: &str) -> laravel::Result<Vec<Body>> {
    // SQL: le cariche di ogni organo in `jsonb_agg`
    crate::sql::query_built(&format!(
        "select b.id, b.code, coalesce(b.name_i18n ->> $1, b.name_i18n ->> 'it') as name, t.code as body_type,
                b.legal_entity_id, b.published,
                coalesce((select jsonb_agg(to_jsonb(x) order by x.starts_on) from ({OFFICES}
                          where o.body_id = b.id and (o.ended_on is null or o.ended_on > (now() at time zone 'Europe/Rome')::date)) x), '[]') as offices,
                coalesce((select jsonb_agg(to_jsonb(x) order by x.ended_on desc, x.starts_on desc) from ({OFFICES}
                          where o.body_id = b.id and o.ended_on <= (now() at time zone 'Europe/Rome')::date) x), '[]') as past_offices
         from body b join body_type t on t.tenant_id = b.tenant_id and t.id = b.body_type_id
         order by t.code, name"
    ))
    .bind(locale)
    .all()
    .await
}

/// Crea o aggiorna l'organo per codice, col nome nella lingua data; l'id dell'organo.
pub async fn upsert(
    code: &str,
    legal_entity_id: Uuid,
    body_type: &str,
    name: &str,
    locale: &str,
) -> Result<Uuid, AppError> {
    // SQL: upsert da un `insert … select` del tipo, che fonde il nome nel jsonb delle altre lingue
    crate::sql::query(
        "insert into body (code, legal_entity_id, body_type_id, name_i18n)
         select $1, $2, t.id, jsonb_build_object($3::text, $4::text) from body_type t where t.code = $5
         on conflict (tenant_id, code) do update
         set legal_entity_id = excluded.legal_entity_id, body_type_id = excluded.body_type_id,
             name_i18n = body.name_i18n || excluded.name_i18n
         returning id",
    )
    .bind(code)
    .bind(legal_entity_id)
    .bind(locale)
    .bind(name)
    .bind(body_type)
    .scalar_optional()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_check_violation() => AppError::GovernanceInvalid("codice dell'organo".into()),
        _ => e.into(),
    })?
    .ok_or_else(|| AppError::GovernanceInvalid(format!("tipo di organo {body_type} sconosciuto")))
}

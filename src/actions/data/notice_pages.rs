//! Le query di `http::handlers::notice_pages` e `http::handlers::public_notices`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

/// L'indirizzo pubblico delle informative di un tipo dell'entità: `/informative/<slug>`.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct NoticePage {
    pub legal_entity_id: Uuid,
    pub kind: String,
    pub slug: String,
    /// L'ordine nella pagina trasparenza (a pari posizione per titolo).
    pub position: i32,
}

/// Un'informativa pubblica elencata nella pagina trasparenza.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PublicNoticeLink {
    pub slug: String,
    /// Il titolo della versione in vigore.
    pub title: String,
}

/// Una versione pubblicata di un'informativa pubblica.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PublicNoticeVersion {
    #[serde(skip)]
    pub id: Uuid,
    pub version: String,
    pub locale: String,
    pub title: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub published_at: DateTime<Utc>,
    /// Assente per la versione in vigore.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub retired_at: Option<DateTime<Utc>>,
}

pub async fn all() -> laravel::Result<Vec<NoticePage>> {
    crate::sql::query(
        "select legal_entity_id, kind, slug, position from notice_page order by position, slug",
    )
    .all()
    .await
}

/// Imposta l'indirizzo e la posizione, o li toglie con `None`; senza posizione resta quella che
/// c'è (0 per uno nuovo).
pub async fn set(
    entity: Uuid,
    kind: &str,
    slug: Option<&str>,
    position: Option<i32>,
) -> laravel::Result<()> {
    // SQL: inserimento o aggiornamento sulla chiave (entità, tipo)
    let q = match slug {
        Some(slug) => crate::sql::query(
            "insert into notice_page (legal_entity_id, kind, slug, position) values ($1, $2, $3, coalesce($4, 0))
             on conflict (tenant_id, legal_entity_id, kind)
             do update set slug = excluded.slug, position = coalesce($4, notice_page.position)",
        )
        .bind(entity)
        .bind(kind)
        .bind(slug)
        .bind(position),
        None => {
            crate::sql::query("delete from notice_page where legal_entity_id = $1 and kind = $2")
                .bind(entity)
                .bind(kind)
        }
    };
    q.exec().await?;
    Ok(())
}

/// Le informative pubbliche dell'entità con una versione in vigore, nella lingua data se c'è.
pub async fn links(entity: Uuid, locale: &str) -> laravel::Result<Vec<PublicNoticeLink>> {
    // SQL: `distinct on` per la versione in vigore di ogni indirizzo, nella lingua data se c'è
    crate::sql::query(
        "select slug, title from (
             select distinct on (p.slug) p.slug, n.title, p.position
             from notice_page p
             join notice n on n.tenant_id = p.tenant_id and n.legal_entity_id = p.legal_entity_id and n.kind = p.kind
             where p.legal_entity_id = $1 and n.published_at is not null and n.retired_at is null
             order by p.slug, (n.locale = $2) desc, n.locale) x
         order by position, title",
    )
    .bind(entity)
    .bind(locale)
    .all()
    .await
}

/// L'entità (nome) e tutte le versioni pubblicate dell'indirizzo, la più recente prima.
pub async fn versions(slug: &str) -> laravel::Result<Option<(String, Vec<PublicNoticeVersion>)>> {
    let entity: Option<String> = crate::sql::query(
        "select e.name from notice_page p
         join legal_entity e on e.tenant_id = p.tenant_id and e.id = p.legal_entity_id
         where p.slug = $1",
    )
    .bind(slug)
    .scalar_optional()
    .await?;
    let Some(name) = entity else {
        return Ok(None);
    };
    let versions = crate::sql::query(
        "select n.id, n.version, n.locale, n.title, n.published_at, n.retired_at
         from notice_page p
         join notice n on n.tenant_id = p.tenant_id and n.legal_entity_id = p.legal_entity_id and n.kind = p.kind
         where p.slug = $1 and n.published_at is not null
         order by n.published_at desc, n.locale",
    )
    .bind(slug)
    .all()
    .await?;
    Ok(Some((name, versions)))
}

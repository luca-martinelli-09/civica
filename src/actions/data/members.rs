//! Le query di `http::handlers::members`.

use uuid::Uuid;

use crate::actions::data::memberships::{MEMBER_SELECT, Member};
use crate::actions::memberships::{MemberFilters, MemberRelation};
use crate::pagination::PageQuery;

#[derive(sqlx::FromRow)]
pub struct Counted {
    #[sqlx(flatten)]
    pub row: Member,
    pub total: i64,
}

/// Una pagina del libro soci coi filtri e l'ordine dato (colonne di `MEMBER_SELECT` come `s`), e
/// quanti sono in tutto.
pub async fn page(
    page: &PageQuery,
    filters: &MemberFilters,
    locale: &str,
    legal_entity_id: Option<Uuid>,
    order: &str,
) -> laravel::Result<(Vec<Counted>, i64)> {
    let without_status = filters.without_status()?;
    // SQL: le righe di `MEMBER_SELECT` filtrate, contate con una finestra e ordinate da un elenco fisso
    page.fetch(
        |limit, offset| {
            filters.bind(
                crate::sql::query_built(&format!(
                    "select s.*, count(*) over () as total
         from ({MEMBER_SELECT} where ($2::uuid is null or m.legal_entity_id = $2) and {}) s
         order by {order}
         limit $3 offset $4",
                    MemberFilters::sql(5)
                ))
                .bind(locale)
                .bind(legal_entity_id)
                .bind(limit)
                .bind(offset),
                MemberRelation::Active,
                without_status,
            )
        },
        |r: &Counted| r.total,
    )
    .await
}

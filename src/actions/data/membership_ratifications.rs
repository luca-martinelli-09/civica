//! Le query di `http::handlers::membership_ratifications`.

use uuid::Uuid;

use crate::actions::data::memberships::{MEMBER_SELECT, Member};
use crate::sql::Fetch as _;

/// I soci non usciti che rispettano `filter` (un frammento fisso del codice), di un'entità se data,
/// per entità e numero di tessera.
pub async fn members_where(
    locale: &str,
    entity: Option<Uuid>,
    filter: &'static str,
) -> laravel::Result<Vec<Member>> {
    // SQL: come nel libro soci (stato dalla regola con una `lateral`)
    crate::sql::query_built(&format!(
        "{MEMBER_SELECT} where ($2::uuid is null or m.legal_entity_id = $2) and m.ended_on is null and {filter}
         order by m.legal_entity_id, m.member_number"
    ))
    .bind(locale)
    .bind(entity)
    .all()
    .await
}

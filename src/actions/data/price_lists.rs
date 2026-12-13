//! Le query di `http::handlers::price_lists`.

use serde::Serialize;
use uuid::Uuid;

use crate::actions::price_lists::PriceItem;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PriceList {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub revenue_nature_code: String,
    #[sqlx(json)]
    pub items: Vec<PriceItem>,
    /// Spazi che lo usano.
    pub spaces: i64,
}

const LISTS: &str = "select l.id, l.code, l.name, l.revenue_nature_code,
        coalesce((select jsonb_agg(jsonb_build_object('code', i.code, 'label', i.label, 'amount_cents', i.amount_cents,
                                                      'condition', i.condition, 'capacity', i.capacity) order by i.sort, i.code)
                  from price_list_item i where i.price_list_id = l.id), '[]') as items,
        (select count(*) from space s where s.price_list_id = l.id
                or exists (select 1 from space_period p where p.space_id = s.id
                           and (p.price_list_id = l.id
                                or jsonb_path_exists(p.hours, '$.*[*] ? (@.price_list == $c)', jsonb_build_object('c', l.code))))) as spaces
     from price_list l";

/// I tariffari dell'ente, per nome.
pub async fn list() -> laravel::Result<Vec<PriceList>> {
    // SQL: voci come `jsonb_agg` e spazi che lo usano con `jsonb_path_exists` sulle fasce orarie
    crate::sql::query_built(&format!("{LISTS} order by l.name"))
        .all()
        .await
}

/// Un tariffario, come nell'elenco.
pub async fn find(id: Uuid) -> laravel::Result<PriceList> {
    // SQL: come nell'elenco
    crate::sql::query_built(&format!("{LISTS} where l.id = $1"))
        .bind(id)
        .one()
        .await
}

/// Il tariffario è usato da un periodo di uno spazio.
pub async fn used(id: Uuid) -> laravel::Result<bool> {
    // SQL: periodi degli spazi che lo usano, anche nelle fasce orarie (`jsonb_path_exists`)
    crate::sql::query(
        "select exists (select 1 from space_period p join price_list l on l.id = $1
                        where p.price_list_id = l.id
                           or jsonb_path_exists(p.hours, '$.*[*] ? (@.price_list == $c)', jsonb_build_object('c', l.code)))",
    )
    .bind(id)
    .scalar_one()
    .await
}

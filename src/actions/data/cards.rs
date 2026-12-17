//! Le query di `http::handlers::cards`.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::pagination::PageQuery;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Card {
    pub id: Uuid,
    pub person_id: Uuid,
    pub first_name: String,
    pub last_name: String,
    pub affiliation_body_id: Uuid,
    pub body_name: String,
    pub section_id: Option<Uuid>,
    pub season_id: Option<Uuid>,
    pub card_number: Option<String>,
    pub card_type: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: NaiveDate,
    pub insurance: Option<String>,
}

pub const CARD_SELECT: &str = "select c.id, c.person_id, p.first_name, p.last_name, c.affiliation_body_id, b.name as body_name,
        c.section_id, c.season_id, c.card_number, c.card_type, c.valid_from, c.valid_to, c.insurance
     from card c
     join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
     join affiliation_body b on b.tenant_id = c.tenant_id and b.id = c.affiliation_body_id";

/// L'ordine dell'elenco; `-` davanti per l'inverso.
#[derive(
    Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::prelude::Enum, utoipa::ToSchema,
)]
pub enum CardSort {
    #[serde(rename = "name")]
    Name,
    #[serde(rename = "-name")]
    NameDesc,
    #[serde(rename = "number")]
    Number,
    #[serde(rename = "-number")]
    NumberDesc,
    #[serde(rename = "type")]
    Type,
    #[serde(rename = "-type")]
    TypeDesc,
    #[serde(rename = "valid_to")]
    ValidTo,
    #[serde(rename = "-valid_to")]
    ValidToDesc,
}

impl CardSort {
    /// Sulle colonne di `CARD_SELECT` (`x`), sempre chiuso da `x.id`, per pagine stabili.
    pub fn sql(self) -> &'static str {
        match self {
            Self::Name => {
                "x.body_name, lower(x.last_name), lower(x.first_name), x.valid_from desc, x.id"
            }
            Self::NameDesc => {
                "x.body_name, lower(x.last_name) desc, lower(x.first_name) desc, x.valid_from desc, x.id"
            }
            Self::Number => "x.card_number nulls last, lower(x.last_name), x.id",
            Self::NumberDesc => "x.card_number desc nulls last, lower(x.last_name), x.id",
            Self::Type => "x.card_type nulls last, lower(x.last_name), x.id",
            Self::TypeDesc => "x.card_type desc nulls last, lower(x.last_name), x.id",
            Self::ValidTo => "x.valid_to, lower(x.last_name), x.id",
            Self::ValidToDesc => "x.valid_to desc, lower(x.last_name), x.id",
        }
    }
}

/// I filtri dell'elenco delle tessere.
pub struct CardFilters<'a> {
    pub affiliation_body_id: Option<Uuid>,
    pub season_id: Option<Uuid>,
    pub valid_on: Option<NaiveDate>,
    pub q: Option<&'a str>,
    pub card_type: Option<&'a str>,
    pub validity: Option<&'static str>,
    pub valid_to_from: Option<NaiveDate>,
    pub valid_to_to: Option<NaiveDate>,
    pub without_number: Option<bool>,
    pub without_type: bool,
    pub sort: CardSort,
}

#[derive(sqlx::FromRow)]
struct Counted {
    #[sqlx(flatten)]
    row: Card,
    total: i64,
}

/// Le tessere della pagina, filtrate e ordinate, con il totale.
pub async fn list(q: &CardFilters<'_>, page: &PageQuery) -> laravel::Result<(Vec<Card>, i64)> {
    let order = q.sort.sql();
    // SQL: join con persona ed ente, filtri facoltativi, conteggio a finestra, ordine da un elenco fisso
    let (rows, total) = page
    .fetch(
        |limit, offset| {
    crate::sql::query_built(&format!(
        "with today as (select (now() at time zone 'Europe/Rome')::date as d)
         select x.*, count(*) over () as total from (
         {CARD_SELECT} where ($1::uuid is null or c.affiliation_body_id = $1) and ($2::uuid is null or c.season_id = $2)
           and ($3::date is null or $3 between c.valid_from and c.valid_to)
           and concat_ws(' ', p.first_name, p.last_name, c.card_number) ilike all($4::text[])
           and ($5::text is null or c.card_type = $5)
           and case $6::text when 'valid' then (select d from today) between c.valid_from and c.valid_to
                             when 'expired' then c.valid_to < (select d from today)
                             when 'future' then c.valid_from > (select d from today) else true end
           and ($7::date is null or c.valid_to >= $7)
           and ($8::date is null or c.valid_to <= $8)
           and ($9::bool is null or (c.card_number is null) = $9)
           and (not $12 or coalesce(c.card_type, '') = '')) x
         order by {order}
         limit $10 offset $11"
    ))
    .bind(q.affiliation_body_id)
    .bind(q.season_id)
    .bind(q.valid_on)
    .bind(crate::actions::persons::search_words(q.q))
    .bind(q.card_type)
    .bind(q.validity)
    .bind(q.valid_to_from)
    .bind(q.valid_to_to)
    .bind(q.without_number)
    .bind(limit)
    .bind(offset)
    .bind(q.without_type)
        },
        |r: &Counted| r.total,
    )
    .await?;
    Ok((rows.into_iter().map(|r| r.row).collect(), total))
}

/// I tipi di tessera usati con un ente di affiliazione.
pub async fn types(affiliation_body_id: Uuid) -> laravel::Result<Vec<(String,)>> {
    // SQL: `distinct` sui tipi di tessera, che il builder non fa
    crate::sql::query(
        "select distinct card_type from card
         where affiliation_body_id = $1 and card_type is not null order by 1",
    )
    .bind(affiliation_body_id)
    .all()
    .await
}

//! I tariffari dell'ente: elenco, creazione, modifica ed eliminazione.

use crate::http::Valid;
use crate::sql::Fetch as _;
use laravel::http::{Created, Json, NoContent};
use laravel::prelude::Authorizable as _;

use laravel::model::{create, row, update};

use serde::Serialize;
use uuid::Uuid;

use crate::actions::conditions;
use crate::actions::price_lists::{PriceItem, invalid};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PriceListItem, PricePolicy};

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

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct PriceListInput {
    pub code: String,
    pub name: String,
    #[serde(default = "nature")]
    pub revenue_nature_code: String,
    pub items: Vec<PriceItem>,
}

fn nature() -> String {
    "specific_consideration".into()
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

/// I tariffari dell'ente. Basta l'accesso: servono anche allo sportello.
#[utoipa::path(get, path = "/price-lists", tag = "bookings", security(("session" = [])),
    responses((status = 200, body = Vec<PriceList>)))]
pub async fn index(_current: CurrentAccount) -> laravel::Result<Json<Vec<PriceList>>> {
    // SQL: voci come `jsonb_agg` e spazi che lo usano con `jsonb_path_exists` sulle fasce orarie
    let rows = crate::sql::query_built(&format!("{LISTS} order by l.name"))
        .all()
        .await?;
    Ok(Json(rows))
}

fn slug(c: &str) -> bool {
    !c.is_empty()
        && c.chars()
            .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '-' || x == '_')
}

async fn check(locale: &str, p: &PriceListInput) -> Result<(), AppError> {
    if !slug(&p.code) || p.name.trim().is_empty() {
        return Err(invalid("codice e nome del tariffario"));
    }
    if p.items.is_empty() {
        return Err(invalid("almeno una tariffa"));
    }
    let catalog = conditions::catalog(locale).await?;
    for (n, i) in p.items.iter().enumerate() {
        if !slug(&i.code)
            || i.label.trim().is_empty()
            || i.amount_cents < 0
            || i.capacity.is_some_and(|c| c < 1)
        {
            return Err(invalid(format!("tariffa {}: codice, nome e prezzo", n + 1)));
        }
        if p.items[..n].iter().any(|x| x.code == i.code) {
            return Err(invalid(format!("tariffa {}: codice ripetuto", i.code)));
        }
        if let Some(cond) = &i.condition {
            conditions::validate(cond, &catalog).map_err(|e| {
                invalid(format!(
                    "tariffa {}: condizione {} ({})",
                    i.code, e.code, e.path
                ))
            })?;
        }
    }
    Ok(())
}

async fn save(id: Uuid, p: &PriceListInput) -> Result<(), AppError> {
    let codes: Vec<&str> = p.items.iter().map(|i| i.code.as_str()).collect();
    PriceListItem::query()
        .filter(PriceListItem::price_list_id.eq(id))
        .filter(PriceListItem::code.is_not_in(codes.clone()))
        .delete()
        .await?;
    for (sort, i) in p.items.iter().enumerate() {
        PriceListItem::upsert(
            [row!(PriceListItem {
                price_list_id: id,
                code: &i.code,
                label: i.label.trim(),
                amount_cents: i.amount_cents,
                condition: i.condition.clone(),
                sort: sort as i16,
                capacity: i.capacity,
            })],
            (
                PriceListItem::tenant_id,
                PriceListItem::price_list_id,
                PriceListItem::code,
            ),
            (
                PriceListItem::label,
                PriceListItem::amount_cents,
                PriceListItem::condition,
                PriceListItem::sort,
                PriceListItem::capacity,
            ),
        )
        .await?;
    }
    Ok(())
}

fn db_error(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        Some(db) if db.is_foreign_key_violation() => {
            invalid("natura dell'entrata sconosciuta, o tariffario usato da uno spazio")
        }
        _ => e.into(),
    }
}

/// Nuovo tariffario. Permesso `structure.manage`.
#[utoipa::path(post, path = "/price-lists", tag = "bookings", request_body = PriceListInput,
    security(("session" = [])),
    responses((status = 201, body = PriceList), (status = 400, body = ErrorBody, description = "`space.invalid` (con `detail`)"),
              (status = 409, body = ErrorBody, description = "`code.taken`")))]
pub async fn store(
    current: CurrentAccount,
    Valid(p): Valid<PriceListInput>,
) -> laravel::Result<Created<PriceList>> {
    current.authorize(PricePolicy::configure, ()).await?;
    check(&current.tenant.default_locale, &p).await?;
    let id = create!(models::PriceList {
        code: &p.code,
        name: p.name.trim(),
        revenue_nature_code: &p.revenue_nature_code,
    })
    .await
    .map_err(db_error)?
    .id;
    save(id, &p).await?;
    // SQL: come nell'elenco
    let made = crate::sql::query_built(&format!("{LISTS} where l.id = $1"))
        .bind(id)
        .one()
        .await?;
    Ok(Created(made))
}

/// Modifica un tariffario: le prenotazioni già fatte tengono il prezzo di allora. Permesso
/// `structure.manage`.
#[utoipa::path(put, path = "/price-lists/{price_list}", tag = "bookings", params(("price_list" = Uuid, Path)),
    request_body = PriceListInput, security(("session" = [])),
    responses((status = 200, body = PriceList), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody)))]
pub async fn update(
    current: CurrentAccount,
    mut price_list: models::PriceList,
    Valid(p): Valid<PriceListInput>,
) -> laravel::Result<Json<PriceList>> {
    current.authorize(PricePolicy::configure, ()).await?;
    check(&current.tenant.default_locale, &p).await?;
    let id = price_list.id;
    update!(price_list {
        name: p.name.trim(),
        revenue_nature_code: &p.revenue_nature_code,
    })
    .await
    .map_err(db_error)?;
    save(id, &p).await?;
    // SQL: come nell'elenco
    let made = crate::sql::query_built(&format!("{LISTS} where l.id = $1"))
        .bind(id)
        .one()
        .await?;
    Ok(Json(made))
}

/// Toglie un tariffario che nessuno spazio usa. Permesso `structure.manage`.
#[utoipa::path(delete, path = "/price-lists/{price_list}", tag = "bookings", params(("price_list" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 204), (status = 400, body = ErrorBody, description = "`space.invalid`: usato da uno spazio"),
              (status = 404, body = ErrorBody)))]
pub async fn destroy(
    current: CurrentAccount,
    price_list: models::PriceList,
) -> laravel::Result<NoContent> {
    current.authorize(PricePolicy::configure, ()).await?;
    let id = price_list.id;
    // SQL: periodi degli spazi che lo usano, anche nelle fasce orarie (`jsonb_path_exists`)
    let used: bool = crate::sql::query(
        "select exists (select 1 from space_period p join price_list l on l.id = $1
                        where p.price_list_id = l.id
                           or jsonb_path_exists(p.hours, '$.*[*] ? (@.price_list == $c)', jsonb_build_object('c', l.code)))",
    )
    .bind(id).scalar_one()
    .await?;
    if used {
        return Err(invalid("il tariffario è usato da un periodo di uno spazio").into());
    }
    price_list
        .delete()
        .await
        .map_err(|e| match crate::sql::db_error(&e) {
            Some(db) if db.is_foreign_key_violation() => {
                invalid("il tariffario è usato da uno spazio")
            }
            _ => e.into(),
        })?;
    Ok(NoContent)
}

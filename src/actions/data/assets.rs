//! Le query di `http::handlers::assets`.

use chrono::NaiveDate;
use laravel::db::{self, col};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::pagination::PageQuery;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AssetRow {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    pub category: String,
    pub category_name: String,
    pub section_id: Uuid,
    pub serial_number: Option<String>,
    pub location: Option<String>,
    pub status: String,
    pub condition: String,
    /// Valori dei campi personalizzati che l'account può vedere, per chiave.
    #[schema(value_type = Object)]
    pub custom: Value,
    /// Accessori compresi, proposti a ogni consegna.
    #[sqlx(json)]
    pub accessories: Vec<String>,
    #[schema(value_type = Option<Object>)]
    pub acquisition: Option<Value>,
    pub value_cents: Option<i64>,
    pub disposed_on: Option<NaiveDate>,
    pub disposal_reason: Option<String>,
    /// Chi lo ha in consegna adesso.
    pub holder_name: Option<String>,
    pub holder_person_id: Option<Uuid>,
    /// Prossima revisione prevista: quella dell'ultima manutenzione registrata.
    pub next_due: Option<NaiveDate>,
}

const ASSETS: &str = "select a.id, a.code, a.name, c.code as category,
        coalesce(c.name_i18n ->> $1, c.name_i18n ->> 'it') as category_name, a.section_id, a.serial_number,
        a.location, a.status, a.condition, a.custom, a.accessories, a.acquisition, a.value_cents, a.disposed_on, a.disposal_reason,
        coalesce(p.first_name || ' ' || p.last_name, o.name) as holder_name, p.id as holder_person_id,
        (select m.next_due from asset_maintenance m where m.asset_id = a.id order by m.done_on desc, m.id desc limit 1) as next_due
     from asset a
     join asset_category c on c.tenant_id = a.tenant_id and c.id = a.asset_category_id
     left join asset_loan l on l.tenant_id = a.tenant_id and l.asset_id = a.id and l.returned_on is null
     left join person p on p.tenant_id = l.tenant_id and p.id = l.person_id
     left join organization o on o.tenant_id = l.tenant_id and o.id = l.organization_id";

#[derive(sqlx::FromRow)]
struct CountedAsset {
    #[sqlx(flatten)]
    row: AssetRow,
    total: i64,
}

/// I filtri dell'elenco dei beni (i testi vuoti sono già `None`).
pub struct AssetFilters<'a> {
    pub q: Option<&'a str>,
    pub location: Option<&'a str>,
    pub category: Option<&'a str>,
    pub status: Option<&'a str>,
    pub due: bool,
    pub condition: Option<&'a str>,
    pub section_id: Option<Uuid>,
    pub on_loan: Option<bool>,
    pub disposed: Option<bool>,
    pub without_location: bool,
    /// `code`, `name`, `location`, `status`, `holder`; `-` davanti per l'inverso.
    pub sort: Option<&'a str>,
}

/// I beni della pagina, filtrati e ordinati, con il totale. Un ordine non ammesso è un errore.
pub async fn list(
    locale: &str,
    f: &AssetFilters<'_>,
    page: &PageQuery,
) -> laravel::Result<(Vec<AssetRow>, i64)> {
    let order = crate::actions::ledger::order_by(
        f.sort,
        "code",
        &[
            ("code", "a.code"),
            ("name", "lower(a.name)"),
            ("location", "lower(a.location)"),
            ("status", "a.status"),
            (
                "holder",
                "lower(coalesce(p.last_name || ' ' || p.first_name, o.name))",
            ),
        ],
        "a.code, a.id",
    )?;
    // SQL: la revisione dall'ultima manutenzione (sottoquery ordinata) e le date del contratto;
    // l'ordine viene dall'elenco ammesso di `order_by`; conteggio a finestra
    let (rows, total) = page
    .fetch(
        |limit, offset| {
    crate::sql::query_built(&format!(
        "{} where concat_ws(' ', a.code, a.name, a.serial_number) ilike all($2::text[])
                    and ($3::text is null or a.location = $3) and ($4::text is null or c.code = $4)
                    and ($5::text is null or a.status = $5)
                    and (not $6 or (a.disposed_on is null
                         and (select m.next_due from asset_maintenance m where m.asset_id = a.id order by m.done_on desc, m.id desc limit 1) <= (now() at time zone 'Europe/Rome')::date + 30))
                    and ($7::text is null or a.condition = $7)
                    and ($8::uuid is null or a.section_id = $8)
                    and ($9::bool is null or $9 = (l.id is not null))
                    and ($10::bool is null or $10 = (a.disposed_on is not null))
                    and (not $13 or coalesce(a.location, '') = '')
         order by {order} limit $11 offset $12",
        ASSETS.replacen("select ", "select count(*) over () as total, ", 1)
    ))
    .bind(locale)
    .bind(crate::actions::persons::search_words(f.q))
    .bind(f.location)
    .bind(f.category)
    .bind(f.status)
    .bind(f.due)
    .bind(f.condition)
    .bind(f.section_id)
    .bind(f.on_loan)
    .bind(f.disposed)
    .bind(limit)
    .bind(offset)
    .bind(f.without_location)
        },
        |r: &CountedAsset| r.total,
    )
    .await?;
    Ok((rows.into_iter().map(|r| r.row).collect(), total))
}

/// Il bene per id o per codice, coi nomi nella lingua data.
pub async fn find(locale: &str, id: Option<Uuid>, code: &str) -> laravel::Result<Option<AssetRow>> {
    // SQL: la stessa lettura dell'elenco (`ASSETS`)
    crate::sql::query_built(&format!("{ASSETS} where a.id = $2 or a.code = upper($3)"))
        .bind(locale)
        .bind(id)
        .bind(code)
        .optional()
        .await
}

/// Le chiavi dei campi dei gruppi dei beni legati a un'altra categoria.
pub async fn keys_of_other_categories(category: Uuid) -> laravel::Result<Vec<String>> {
    db::table("custom_field_def as d")
        .join("custom_field_group as g", col("g.id").eq(col("d.group_id")))
        .filter(col("g.entity").eq("asset") & col("g.asset_category_id").ne(category))
        .pluck("d.key")
        .await
}

/// Il numero più alto dei codici dei beni con quel prefisso, se ce ne sono.
pub async fn last_number(prefix: &str) -> laravel::Result<Option<i32>> {
    // SQL: il numero dal codice con un'espressione regolare
    crate::sql::query("select max(substring(code from '^' || $1 || '-([0-9]+)$')::int) from asset")
        .bind(prefix)
        .scalar_one()
        .await
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct LoanHistory {
    pub id: Uuid,
    pub holder_name: String,
    pub person_id: Option<Uuid>,
    pub kind: String,
    pub starts_on: NaiveDate,
    pub due_on: Option<NaiveDate>,
    pub returned_on: Option<NaiveDate>,
    pub condition_out: Option<String>,
    pub condition_in: Option<String>,
    pub signed_received_on: Option<NaiveDate>,
    #[sqlx(json)]
    pub accessories: Vec<String>,
    /// Accessori non ancora rientrati dopo la restituzione.
    #[sqlx(json)]
    pub accessories_missing: Vec<String>,
}

/// Lo storico delle consegne del bene, dalla più recente.
pub async fn loans(asset: Uuid) -> laravel::Result<Vec<LoanHistory>> {
    // SQL: chi l'ha avuto (persona o organizzazione) e le date del contratto
    crate::sql::query(
        "select l.id, coalesce(p.first_name || ' ' || p.last_name, o.name) as holder_name, l.person_id, l.kind,
                l.starts_on, l.due_on, l.returned_on, l.condition_out, l.condition_in, l.signed_received_on,
                l.accessories, l.accessories_missing
         from asset_loan l
         left join person p on p.tenant_id = l.tenant_id and p.id = l.person_id
         left join organization o on o.tenant_id = l.tenant_id and o.id = l.organization_id
         where l.asset_id = $1 order by l.starts_on desc, l.created_at desc",
    )
    .bind(asset).all()
    .await
}

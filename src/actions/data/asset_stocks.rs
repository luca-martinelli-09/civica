//! Le query di `http::handlers::asset_stocks`.

use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

#[derive(Serialize, db::FromRow, utoipa::ToSchema)]
pub struct StockRow {
    pub id: Uuid,
    pub category: String,
    pub category_name: String,
    pub section_id: Uuid,
    pub variant: String,
    pub location: String,
    pub quantity_total: i32,
    /// Totale meno le consegne aperte.
    pub quantity_available: i64,
}

/// Gli articoli a quantità col disponibile, coi nomi delle categorie nella lingua data.
pub async fn list(locale: &str) -> laravel::Result<Vec<StockRow>> {
    db::table("asset_stock as s")
        .join("asset_category as c", col("c.id").eq(col("s.asset_category_id")))
        .select(["s.id", "c.code as category"])
        .add_select([
            db::raw!("coalesce(c.name_i18n ->> {locale}, c.name_i18n ->> 'it')")
                .alias("category_name"),
        ])
        .add_select([
            "s.section_id",
            "s.variant",
            "s.location",
            "s.quantity_total",
        ])
        // il disponibile: il totale meno i pezzi delle consegne aperte
        .add_select([db::raw!(
            "s.quantity_total - coalesce((select sum(l.quantity) from asset_loan l
                                          where l.asset_stock_id = s.id and l.returned_on is null), 0)"
        )
        .alias("quantity_available")])
        .order_by("category_name")
        .order_by("s.variant")
        .order_by("s.location")
        .get()
        .await
}

/// I pezzi in consegna (non restituiti) dell'articolo: categoria, sezione, variante, ubicazione.
pub async fn lent(
    category: Uuid,
    section: Uuid,
    variant: &str,
    location: &str,
) -> laravel::Result<i64> {
    Ok(db::table("asset_loan as l")
        .join("asset_stock as s", col("s.id").eq(col("l.asset_stock_id")))
        .filter(
            col("s.asset_category_id").eq(category)
                & col("s.section_id").eq(section)
                & col("s.variant").eq(variant)
                & col("s.location").eq(location)
                & col("l.returned_on").is_null(),
        )
        .sum("l.quantity")
        .await?
        .unwrap_or(0))
}

//! Le query di `http::handlers::public_cards`.

use laravel::db::{self, col};

use crate::actions::data::portal_cards::{CARD_SELECT, PortalCard};
use crate::sql::Fetch as _;

/// La tessera col codice (già in maiuscolo), se c'è.
pub async fn find(locale: &str, code: &str) -> laravel::Result<Option<PortalCard>> {
    // SQL: la tessera con entità, stato e copertura da più tabelle (`CARD_SELECT`)
    crate::sql::query_built(&format!("{CARD_SELECT} where m.card_code = $2"))
        .bind(locale)
        .bind(code)
        .optional()
        .await
}

/// Nome e iniziale del cognome del titolare della tessera (`code` già in maiuscolo).
pub async fn holder(code: &str) -> laravel::Result<String> {
    db::table("membership as m")
        .join(
            "person as p",
            col("p.tenant_id").eq(col("m.tenant_id")) & col("p.id").eq(col("m.person_id")),
        )
        .select([db::raw!("p.first_name || ' ' || left(p.last_name, 1) || '.'").alias("holder")])
        .filter(col("m.card_code").eq(code))
        .sole()
        .await
}

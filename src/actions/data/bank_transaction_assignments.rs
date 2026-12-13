//! Le query di `http::handlers::bank_transaction_assignments`.

use chrono::NaiveDate;
use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Il socio da rinnovare e il suo tipo di tessera: persona, ente, id del tipo, `period_kind`,
/// mesi, giorni, inizio fisso, giorno di rinnovo e se il giorno è già coperto da un periodo.
pub type Renewal = (
    Option<Uuid>,
    Option<Uuid>,
    Uuid,
    String,
    i32,
    i32,
    Option<String>,
    Option<String>,
    bool,
);

/// Id e natura fiscale della categoria d'entrata col codice dato.
pub async fn revenue_category(code: &str) -> laravel::Result<Option<(Uuid, String)>> {
    db::table("revenue_category")
        .select(["id", "revenue_nature_code"])
        .filter(col("code").eq(code))
        .first::<(Uuid, String)>()
        .await
}

/// Collega un'etichetta della prima nota al movimento creato.
pub async fn tag(tag: Uuid, source: &str, created: Uuid) -> laravel::Result<()> {
    db::table("tag_link")
        .insert(values! { tag_id: tag, source: source, source_id: created })
        .await?;
    Ok(())
}

/// Se il conto è della stessa entità.
pub async fn same_entity(account: Uuid, entity: Uuid) -> laravel::Result<bool> {
    db::table("cash_account")
        .filter(col("id").eq(account) & col("legal_entity_id").eq(entity))
        .exists()
        .await
}

/// Il socio ancora attivo dell'entità, col suo tipo di tessera e la copertura del giorno.
pub async fn renewal(
    membership: Uuid,
    booked_on: NaiveDate,
    entity: Uuid,
) -> laravel::Result<Option<Renewal>> {
    // SQL: durata del tipo di tessera, con i giorni a 0
    crate::sql::query(
        "select m.person_id, m.organization_id, t.id, t.period_kind,
                t.duration_months, 0, t.fixed_start, t.rollover_day,
                exists (select 1 from membership_period p where p.membership_id = m.id
                          and $2 between p.starts_on and p.ends_on)
         from membership m join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
         where m.id = $1 and m.legal_entity_id = $3 and m.ended_on is null",
    )
    .bind(membership)
    .bind(booked_on)
    .bind(entity).optional()
    .await
}

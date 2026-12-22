//! Le query di `http::handlers::offers`.

use chrono::NaiveDate;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::actions::offers::{ALIVE, name};
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Offer {
    pub id: Uuid,
    pub code: Option<String>,
    pub name: String,
    pub offer_type_id: Option<Uuid>,
    pub type_name: Option<String>,
    pub section_id: Uuid,
    pub season_id: Option<Uuid>,
    /// Posti; assente = illimitati.
    pub capacity: Option<i32>,
    pub waitlist_enabled: bool,
    /// Lista d'attesa a tempo: ore per confermare il posto liberato; assente = il posto passa subito.
    pub waitlist_offer_hours: Option<i32>,
    pub requires_approval: bool,
    /// Firme dei tutori per un minore: `one`, `one_with_declaration`, `both`; assente = dal tipo.
    pub guardian_signature_rule: Option<String>,
    /// I metodi con cui si paga, fra quelli dell'entità; vuoto = tutti.
    #[sqlx(json)]
    pub payment_methods: Vec<String>,
    /// Finestre `[ { from, to, condition } ]`, istanti ISO 8601.
    #[schema(value_type = Vec<Object>)]
    pub enrollment_windows: Value,
    pub starts_on: Option<NaiveDate>,
    pub ends_on: Option<NaiveDate>,
    /// `draft`, `published`, `closed`, `archived`.
    pub status: String,
    /// In primo piano nella home del portale.
    pub featured: bool,
    /// Il posto nel portale e sulle pagine pubbliche; assente = dopo quelle ordinate, per nome.
    pub sort: Option<i32>,
    /// Il testo mostrato al posto del prezzo di partenza.
    pub price_label: Option<String>,
    /// Le schede delle attività non mostrano il prezzo.
    pub price_hidden: bool,
    /// Iscrizioni che occupano un posto.
    pub taken: i64,
    pub waitlisted: i64,
}

fn offer_select() -> String {
    format!(
        "select o.id, o.code, {} as name, o.offer_type_id, {} as type_name, o.section_id, o.season_id,
                o.capacity, o.waitlist_enabled, o.waitlist_offer_hours, o.requires_approval, o.guardian_signature_rule, o.payment_methods, o.enrollment_windows, o.starts_on, o.ends_on,
                o.status, o.featured, o.sort, o.price_label, o.price_hidden,
                (select count(*) from enrollment e where e.tenant_id = o.tenant_id and e.offer_id = o.id
                   and e.status in {ALIVE}) as taken,
                (select count(*) from enrollment e where e.tenant_id = o.tenant_id and e.offer_id = o.id
                   and e.status = 'waitlisted') as waitlisted
         from offer o left join offer_type t on t.tenant_id = o.tenant_id and t.id = o.offer_type_id",
        name("o.name_i18n"),
        name("t.name_i18n")
    )
}

/// Le offerte non nel cestino, le archiviate in fondo, coi nomi nella lingua data.
pub async fn list(locale: &str) -> laravel::Result<Vec<Offer>> {
    // SQL: posti occupati e lista d'attesa da sottoquery, nomi nella lingua dalla join col tipo
    crate::sql::query_built(&format!(
        "{} where o.deleted_at is null order by o.status = 'archived', o.starts_on desc nulls last, name",
        offer_select()
    ))
    .bind(locale)
    .all()
    .await
}

/// Dà alle offerte l'ordine dell'elenco; le altre restano dove sono.
pub async fn reorder(ids: &[Uuid]) -> laravel::Result<()> {
    // SQL: la posizione viene dall'elenco (`with ordinality`); si scrivono solo quelle che cambiano
    crate::sql::query(
        "update offer o set sort = x.n
         from unnest($1::uuid[]) with ordinality x(id, n)
         where o.id = x.id and o.deleted_at is null and o.sort is distinct from x.n",
    )
    .bind(ids)
    .exec()
    .await?;
    Ok(())
}

/// L'offerta, se non è nel cestino.
pub async fn find(locale: &str, id: Uuid) -> laravel::Result<Option<Offer>> {
    // SQL: come nell'elenco
    crate::sql::query_built(&format!(
        "{} where o.id = $2 and o.deleted_at is null",
        offer_select()
    ))
    .bind(locale)
    .bind(id)
    .optional()
    .await
}

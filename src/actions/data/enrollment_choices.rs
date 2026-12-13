//! Le query di `http::handlers::enrollment_choices`.

use chrono::NaiveDate;
use laravel::db::{self, col, values};
use laravel::time::Timestamp;
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Segna come tolte, da adesso, le scelte ancora attive dell'iscrizione fra quelle date.
pub async fn remove_options(enrollment: Uuid, removed: &[Uuid]) -> laravel::Result<()> {
    db::table("enrollment_option")
        .filter(col("enrollment_id").eq(enrollment) & col("removed_at").is_null())
        .filter(col("offer_option_choice_id").is_in(removed))
        .update(values! { removed_at: laravel::now().timestamp() })
        .await?;
    Ok(())
}

/// Aggiunge la scelta all'iscrizione; tolta e rimessa, torna la stessa riga.
pub async fn add_option(enrollment: Uuid, choice: Uuid) -> laravel::Result<()> {
    db::table("enrollment_option")
        .upsert(
            values! {
                enrollment_id: enrollment,
                offer_option_choice_id: choice,
                removed_at: None::<Timestamp>,
            },
            ["tenant_id", "enrollment_id", "offer_option_choice_id"],
            ["removed_at"],
        )
        .await?;
    Ok(())
}

/// Crea il supplemento della scelta con entità, sezione, stagione ed esercizio dell'iscrizione;
/// ne dà l'id.
pub async fn insert_charge(
    enrollment: Uuid,
    choice: &Uuid,
    locale: &str,
    created_by: Uuid,
    enrolled_on: NaiveDate,
    applied_rules: serde_json::Value,
) -> laravel::Result<Uuid> {
    // SQL: `insert … select` con entità, sezione, stagione ed esercizio presi dall'offerta
    crate::sql::query(
        "insert into charge (legal_entity_id, section_id, person_id, enrollment_id, source, description, season_id,
                             fiscal_year, list_amount_cents, created_by_account_id, revenue_nature_code,
                             offer_option_choice_id, applied_rules)
         select s.legal_entity_id, s.id, e.person_id, e.id, 'enrollment',
                coalesce(c.label_i18n ->> $3, c.label_i18n ->> 'it'), o.season_id,
                (extract(year from $5::date)
                 - case when extract(month from $5::date) < l.fiscal_year_start_month then 1 else 0 end)::smallint,
                c.price_cents, $4, 'specific_consideration', c.id, $6
         from enrollment e
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         join section s on s.tenant_id = o.tenant_id and s.id = o.section_id
         join legal_entity l on l.tenant_id = s.tenant_id and l.id = s.legal_entity_id
         join offer_option_choice c on c.tenant_id = e.tenant_id and c.id = $2
         where e.id = $1
         returning id",
    )
    .bind(enrollment)
    .bind(choice)
    .bind(locale)
    .bind(created_by)
    .bind(enrolled_on)
    .bind(applied_rules).scalar_one()
    .await
}

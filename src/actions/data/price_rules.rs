//! Le query di `http::handlers::price_rules`.

use chrono::NaiveDate;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::error::AppError;
use crate::sql::Fetch as _;
use crate::support::time::to_naive;

#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, utoipa::ToSchema)]
pub struct PriceRule {
    pub code: String,
    pub name: String,
    #[schema(value_type = Object)]
    pub condition: Value,
    #[schema(value_type = Object)]
    pub effect: Value,
    #[serde(default = "crate::support::yes")]
    pub combinable: bool,
    #[serde(default)]
    pub priority: i32,
    #[serde(default)]
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_from: Option<laravel::time::civil::Date>,
    #[serde(default)]
    #[schema(value_type = Option<NaiveDate>)]
    pub valid_to: Option<laravel::time::civil::Date>,
    #[serde(default = "crate::support::yes")]
    pub active: bool,
}

/// Salva la regola (nuova o con lo stesso codice), col nome nella lingua data.
pub async fn upsert(locale: &str, r: &PriceRule) -> Result<(), AppError> {
    // SQL: upsert che fonde il nome nel jsonb delle lingue
    crate::sql::query(
        "insert into price_rule (code, name_i18n, condition, effect, combinable, priority, valid_from, valid_to, active)
         values ($1, jsonb_build_object($2::text, $3::text), $4, $5, $6, $7, $8, $9, $10)
         on conflict (tenant_id, code) do update
         set name_i18n = price_rule.name_i18n || excluded.name_i18n, condition = excluded.condition,
             effect = excluded.effect, combinable = excluded.combinable, priority = excluded.priority,
             valid_from = excluded.valid_from, valid_to = excluded.valid_to, active = excluded.active",
    )
    .bind(&r.code)
    .bind(locale)
    .bind(r.name.trim())
    .bind(&r.condition)
    .bind(&r.effect)
    .bind(r.combinable)
    .bind(r.priority)
    .bind(r.valid_from.map(to_naive))
    .bind(r.valid_to.map(to_naive))
    .bind(r.active)
    .exec()
    .await
    .map_err(|_| AppError::PriceInvalid("date di validità".into()))?;
    Ok(())
}

/// Le ultime 30 iscrizioni vive: id, persona, offerta, giorno e righe scontabili del listino.
pub async fn recent_enrollments(
    locale: &str,
) -> laravel::Result<Vec<(Uuid, String, String, NaiveDate, Vec<i64>)>> {
    // SQL: righe di listino e scelte a pagamento come array (`array` di una `union all`)
    crate::sql::query(
        "select e.id, p.first_name || ' ' || p.last_name, coalesce(o.name_i18n ->> $1, o.name_i18n ->> 'it'),
                ((e.created_at at time zone 'UTC') at time zone 'Europe/Rome')::date,
                array(select op.amount_cents from offer_price op
                      where op.tenant_id = e.tenant_id and op.offer_id = e.offer_id and op.mandatory and op.discountable
                        and (op.participant_category is null or op.participant_category = e.participant_category)
                      -- le scelte a pagamento (es. le settimane), scontabili come all'addebito
                      union all
                      select c.price_cents from enrollment_option x
                      join offer_option_choice c on c.tenant_id = x.tenant_id and c.id = x.offer_option_choice_id
                      where x.tenant_id = e.tenant_id and x.enrollment_id = e.id and x.removed_at is null
                        and c.price_cents > 0)
         from enrollment e
         join person p on p.tenant_id = e.tenant_id and p.id = e.person_id
         join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
         where e.status not in ('withdrawn', 'rejected', 'transferred', 'waitlisted')
         order by e.created_at desc limit 30",
    )
    .bind(locale)
    .all()
    .await
}

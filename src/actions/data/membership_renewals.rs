//! Le query di `http::handlers::membership_renewals`.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Tipo di tessera di un socio e se è già coperto il giorno del pagamento.
pub type RenewalRow = (Uuid, String, i32, i32, Option<String>, Option<String>, bool);

/// Il tipo di tessera di un socio non cessato e se `paid_on` è già coperto.
pub async fn renewal(id: Uuid, paid_on: NaiveDate) -> laravel::Result<Option<RenewalRow>> {
    // SQL: durata del tipo di tessera da un `interval`
    crate::sql::query(
        "select t.id, t.period_kind, t.duration_months, 0, t.fixed_start, t.rollover_day,
                    exists (select 1 from membership_period p where p.membership_id = m.id
                              and $2 between p.starts_on and p.ends_on)
             from membership m join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
             where m.id = $1 and m.ended_on is null",
    )
    .bind(id)
    .bind(paid_on)
    .optional()
    .await
}

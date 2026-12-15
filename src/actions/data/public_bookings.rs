//! Le query di `http::handlers::public_bookings`.

use chrono::{DateTime, Utc};
use laravel::db;
use uuid::Uuid;

use crate::sql::Fetch as _;

/// La prenotazione da gestire: codice, nome dello spazio, spazio, inizio, fine, stato, scadenza
/// del blocco, importo, pagata, motivo dell'annullo, posto ancora libero.
pub type ManagedRow = (
    String,
    String,
    Uuid,
    DateTime<Utc>,
    DateTime<Utc>,
    String,
    Option<DateTime<Utc>>,
    i64,
    bool,
    Option<String>,
    bool,
);

/// La riga della prenotazione da gestire, coi nomi nella lingua data.
pub async fn managed_row(booking: Uuid, locale: &str) -> laravel::Result<ManagedRow> {
    // SQL: pagato e posto libero da sottoquery su quote, incassi e intervalli `tsrange`
    crate::sql::query_built(&format!(
        "select b.code, coalesce(s.name_i18n ->> $2, s.name_i18n ->> 'it'), b.space_id, b.starts_at at time zone 'UTC',
                    b.ends_at at time zone 'UTC', b.status, b.hold_expires_at at time zone 'UTC', coalesce((b.rate_applied ->> 'total_cents')::bigint, 0),
                    b.charge_id is not null and not exists (select 1 from charge c where c.id in {charges} and not {paid}),
                    b.cancel_reason,
                    not exists (select 1 from space_occupation o where o.space_id = b.space_id
                                  and tsrange(o.starts_at, o.ends_at) && tsrange(b.starts_at, b.ends_at)
                                  and not (s.shared_capacity is not null and o.source = 'shared'))
                    and (s.shared_capacity is null
                         or s.shared_capacity >= b.party_size + coalesce((select sum(x.party_size) from booking x
                              where x.space_id = b.space_id and x.status in {active}
                                and tsrange(x.starts_at, x.ends_at) && tsrange(b.starts_at, b.ends_at)), 0))
             from booking b join space s on s.tenant_id = b.tenant_id and s.id = b.space_id
             where b.id = $1",
        charges = crate::booking_shares::CHARGES_OF,
        paid = crate::booking_shares::PAID,
        active = crate::booking_flow::ACTIVE
    ))
    .bind(booking)
    .bind(locale).one()
    .await
}

/// I pass della prenotazione (intestatario, codice, già entrato), in ordine.
pub async fn passes(booking: Uuid) -> laravel::Result<Vec<(String, String, bool)>> {
    db::table("booking_pass as p")
        .select(["p.holder", "p.code"])
        .add_select([db::raw!(
            "exists (select 1 from checkin c where c.booking_pass_id = p.id and c.conflict is null)"
        )
        .alias("entered")])
        .filter(db::col("p.booking_id").eq(booking))
        .order_by("p.seq")
        .get()
        .await
}

/// Le rate ancora da pagare di chi ha prenotato (non le quote degli altri).
pub async fn unpaid(booking: Uuid) -> laravel::Result<Vec<Uuid>> {
    // SQL: residuo della rata dagli incassi riusciti
    crate::sql::query(
        "select i.id from booking b
         join installment i on i.tenant_id = b.tenant_id and i.charge_id = b.charge_id and i.cancelled_at is null
         where b.id = $1 and i.amount_cents > coalesce((select sum(pa.amount_cents) from payment_allocation pa
             join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
             where pa.installment_id = i.id and p.status = 'succeeded'), 0)
         order by i.seq",
    )
    .bind(booking)
    .scalar_all()
    .await
}

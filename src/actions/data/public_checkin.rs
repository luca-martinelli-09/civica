//! Le query di `http::handlers::public_checkin`.

use laravel::db::{self, col};
use laravel::time::Timestamp;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::checkin::{DETAIL, HOLDER, PASS_HOLDER, VALID, access_hash};
use crate::sql::Fetch as _;

#[derive(db::FromRow)]
pub struct Access {
    pub id: Uuid,
    pub list: Uuid,
    pub valid_from: Timestamp,
    pub valid_until: Timestamp,
    pub list_name: String,
    pub space_name: String,
    pub allow_offline: bool,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OfflineBooking {
    pub code: String,
    pub holder: String,
    pub people: i32,
    pub detail: String,
    /// Già passata da questa lista.
    pub passed: bool,
}

/// Quante prenotazioni valide sono passate dalla lista.
pub async fn passed(list: Uuid) -> laravel::Result<i64> {
    // SQL: il giorno della prenotazione nell'ora locale (`at time zone`)
    crate::sql::query_built(&format!(
        "select count(*) from checkin c join booking b on b.tenant_id = c.tenant_id and b.id = c.booking_id
         where c.checkin_list_id = $1 and c.conflict is null and {VALID}"
    ))
    .bind(list)
    .scalar_one()
    .await
}

/// L'accesso del volontario col codice, se non è revocato ed è nel suo periodo (più `grace_hours`
/// dopo la scadenza).
pub async fn access(code: &str, locale: &str, grace_hours: i32) -> laravel::Result<Option<Access>> {
    db::table("checkin_access as a")
        .join(
            "checkin_list as l",
            col("l.tenant_id").eq(col("a.tenant_id")) & col("l.id").eq(col("a.checkin_list_id")),
        )
        .join(
            "space as s",
            col("s.tenant_id").eq(col("l.tenant_id")) & col("s.id").eq(col("l.space_id")),
        )
        .select(["a.id", "l.id as list", "a.valid_from", "a.valid_until", "l.name as list_name"])
        .add_select(["l.allow_offline"])
        .add_select([db::raw!(
            "coalesce(s.name_i18n ->> {locale}, s.name_i18n ->> 'it')"
        )
        .alias("space_name")])
        .filter(col("a.code_hash").eq(access_hash(code)) & col("a.revoked_at").is_null())
        // l'ora del database, come per le altre scadenze
        .filter(db::raw!(
            "now() >= a.valid_from and now() < a.valid_until + make_interval(hours => {grace_hours}::int)"
        ))
        .first()
        .await
}

/// Le prenotazioni di oggi della lista, con i codici per persona, per controllare senza rete.
pub async fn offline_bookings(list: Uuid) -> laravel::Result<Vec<OfflineBooking>> {
    // SQL: `union all` di prenotazioni e codici per persona, col giorno nell'ora locale
    crate::sql::query_built(&format!(
        "select b.code, {HOLDER} as holder, b.party_size as people, {DETAIL} as detail,
                exists (select 1 from checkin c where c.checkin_list_id = l.id and c.booking_id = b.id
                        and c.conflict is null) as passed
         from checkin_list l join booking b on b.tenant_id = l.tenant_id and b.space_id = l.space_id
         where l.id = $1 and b.code is not null and {VALID}
         union all
         select x.code, {PASS_HOLDER}, 1, {DETAIL},
                exists (select 1 from checkin c where c.checkin_list_id = l.id and c.booking_pass_id = x.id
                        and c.conflict is null)
         from checkin_list l join booking b on b.tenant_id = l.tenant_id and b.space_id = l.space_id
         join booking_pass x on x.tenant_id = b.tenant_id and x.booking_id = b.id
         where l.id = $1 and {VALID}
         order by 1"
    ))
    .bind(list)
    .all()
    .await
}

/// Se lo stesso passaggio dello stesso dispositivo è già registrato.
pub async fn seen(
    list: Uuid,
    booking: Uuid,
    pass: Option<Uuid>,
    device: &str,
    at: Timestamp,
) -> laravel::Result<bool> {
    db::table("checkin")
        .filter(col("checkin_list_id").eq(list) & col("booking_id").eq(booking))
        .filter(pass.map(|p| col("booking_pass_id").eq(p)))
        .filter(col("device_id").eq(device) & col("at").eq(at))
        .exists()
        .await
}

//! Liste d'ingresso delle prenotazioni: una lista per ingresso di uno spazio o di un evento. Il
//! passaggio lo fa la segreteria (`payment.record` o `ticket.sell`) oppure un volontario con un
//! codice d'accesso a scadenza (`public_checkin`).

use crate::sql::Fetch as _;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::checkin::VALID;
use crate::auth::CurrentAccount;
use crate::models::SpacePolicy;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct CheckinList {
    pub id: Uuid,
    pub space_id: Uuid,
    pub space_name: String,
    pub code: String,
    pub name: String,
    pub allow_offline: bool,
    /// Prenotazioni già passate oggi.
    pub passed: i64,
    /// Prenotazioni di oggi che possono passare.
    pub expected: i64,
    /// Passaggi doppi arrivati dai dispositivi senza rete.
    pub duplicates: i64,
}

const LISTS: &str = "select l.id, l.space_id, coalesce(s.name_i18n ->> $1, s.name_i18n ->> 'it') as space_name,
            l.code, l.name, l.allow_offline,
            (select count(*) from checkin c join booking b on b.tenant_id = c.tenant_id and b.id = c.booking_id
             where c.checkin_list_id = l.id and c.conflict is null and VALID) as passed,
            (select count(*) from checkin c where c.checkin_list_id = l.id and c.conflict = 'duplicate') as duplicates,
            (select count(*) from booking b where b.space_id = l.space_id and VALID) as expected
     from checkin_list l join space s on s.tenant_id = l.tenant_id and s.id = l.space_id";

/// Le liste con passati e attesi di oggi (si completa con `where … order by`).
pub(crate) fn lists_sql() -> String {
    LISTS.replace("VALID", VALID)
}

/// Tutte le liste d'ingresso degli spazi attivi, per la pagina dell'ingresso. Permesso
/// `person.read`.
#[utoipa::path(get, path = "/checkin-lists", tag = "bookings",
    security(("session" = [])), responses((status = 200, body = Vec<CheckinList>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<CheckinList>>> {
    current.authorize(SpacePolicy::view_any, ()).await?;
    // SQL: passati e attesi di oggi, col giorno nell'ora locale (`at time zone`)
    let rows = crate::sql::query_built(&format!(
        "{} where s.booking_status in ('published', 'hidden') order by 3, l.code",
        lists_sql()
    ))
    .bind(&current.tenant.default_locale)
    .all()
    .await?;
    Ok(Json(rows))
}

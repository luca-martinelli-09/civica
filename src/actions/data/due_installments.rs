//! Le query di `http::handlers::due_installments`.

use crate::actions::dunning::{OPEN, Open};
use crate::sql::Fetch as _;

/// Le rate aperte che scadono entro `days` giorni da oggi (anche le scadute), per scadenza e nome.
pub(crate) async fn open_within(days: i32) -> laravel::Result<Vec<Open>> {
    // SQL: come le rate aperte dei solleciti, entro un intervallo di giorni
    crate::sql::query_built(&format!(
        "{OPEN} and i.due_date <= (now() at time zone 'Europe/Rome')::date + make_interval(days => $1) order by i.due_date, person_name, i.id"
    ))
    .bind(days)
    .all()
    .await
}

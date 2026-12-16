//! Gli spazi che si possono prenotare, per chi accede, e i loro orari per il calendario.

use crate::http::Query;
use laravel::http::Json;

use crate::actions::bookings::{BookableSpace, bookable_spaces};
use crate::auth::CurrentAccount;
use crate::permissions::{PAYMENT_RECORD, has};

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OnlySpace {
    /// Solo lo spazio con questo codice: col link diretto si vede anche se è nascosto.
    #[param(nullable)]
    pub space: Option<String>,
    /// Come le vede il portale: i nascosti solo col link diretto, anche per la segreteria.
    #[serde(default)]
    pub portal: bool,
}

/// Gli spazi che si possono prenotare; la segreteria vede anche i nascosti, tranne che dal portale
/// (`portal`), dove si vede quello che vedono le famiglie. Basta l'accesso.
#[utoipa::path(get, path = "/bookable-spaces", tag = "bookings", params(OnlySpace), security(("session" = [])),
    responses((status = 200, body = Vec<BookableSpace>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<OnlySpace>,
) -> laravel::Result<Json<Vec<BookableSpace>>> {
    let office = !q.portal && has(current.id, PAYMENT_RECORD).await?;
    let rows = bookable_spaces(
        &current.tenant.default_locale,
        false,
        q.space.as_deref(),
        office,
    )
    .await?;
    Ok(Json(rows))
}

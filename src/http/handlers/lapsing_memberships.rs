//! Soci scaduti oltre la tolleranza: l'elenco proposto al consiglio per la decadenza.

use laravel::http::Json;
use laravel::prelude::Query;

use crate::auth::CurrentAccount;
use crate::http::handlers::membership_ratifications::{EntityFilter, members_where};
use crate::http::handlers::memberships::Member;

/// Soci scaduti oltre la tolleranza: lo stato calcolato non vale più come socio in regola. È
/// l'elenco proposto al consiglio; la decadenza è uno stato manuale con la delibera.
/// Permesso `person.read`.
#[utoipa::path(get, path = "/memberships/lapsing", tag = "members", params(EntityFilter),
    security(("session" = [])), responses((status = 200, body = Vec<Member>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<EntityFilter>,
) -> laravel::Result<Json<Vec<Member>>> {
    Ok(Json(
        members_where(
            &current,
            q.legal_entity_id,
            "not m.status_is_manual and m.status_code is not null and r.counts_as_member is false",
        )
        .await?,
    ))
}

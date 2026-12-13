//! Chiusura di cassa per operatore (analisi M7): ogni operatore vede i contanti che ha incassato
//! per un'entità dall'ultima chiusura, conta la cassa e la chiude; la differenza resta nello storico.
//! Un incasso in contanti entra in una chiusura sola.

use crate::http::Query;
use crate::http::Valid;
use laravel::http::{Created, Json};
use laravel::prelude::Authorizable as _;
use uuid::Uuid;

use crate::actions::cash_closings::{self, CashClosing, ClosingPage, ClosingsQuery, OpenCash};
use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::PaymentPolicy;
use crate::pagination::PageQuery;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct EntityQuery {
    pub legal_entity_id: Uuid,
}

/// Contanti incassati dall'operatore per l'entità e non ancora chiusi. Permesso `payment.record`.
#[utoipa::path(get, path = "/cash/open", tag = "money", params(EntityQuery), security(("session" = [])),
    responses((status = 200, body = OpenCash)))]
pub async fn pending(
    current: CurrentAccount,
    Query(q): Query<EntityQuery>,
) -> laravel::Result<Json<OpenCash>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    Ok(Json(
        cash_closings::open(current.id, q.legal_entity_id).await?,
    ))
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ClosingInput {
    pub legal_entity_id: Uuid,
    /// Contanti contati in cassa.
    pub counted_cents: i64,
    #[serde(default)]
    pub note: Option<String>,
}

/// Chiude la cassa dell'operatore per l'entità: tutti i contanti aperti, il contato e la
/// differenza. Una differenza vuole una nota. Permesso `payment.record`.
#[utoipa::path(post, path = "/cash/closings", tag = "money", request_body = ClosingInput, security(("session" = [])),
    responses((status = 201, body = CashClosing), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)")))]
pub async fn store(
    current: CurrentAccount,
    Valid(c): Valid<ClosingInput>,
) -> laravel::Result<Created<CashClosing>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let closing = cash_closings::close(
        current.id,
        c.legal_entity_id,
        c.counted_cents,
        c.note.as_deref(),
    )
    .await?;
    Ok(Created(closing))
}

/// Chiusure di cassa dell'entità, di tutti gli operatori, dalle più recenti e a pagine.
/// Permesso `payment.record`.
#[utoipa::path(get, path = "/cash/closings", tag = "money", params(ClosingsQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = ClosingPage),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<ClosingsQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<ClosingPage>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    Ok(Json(cash_closings::page(&q, &page).await?))
}

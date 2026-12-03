//! La prima nota (analisi M12): i movimenti di tutte le origini, filtrabili ed esportabili, e la
//! classificazione con tag e centri di costo. La lettura dei movimenti è in `actions::ledger`.

use crate::http::Query;
use crate::http::Valid;
use crate::sql::Fetch as _;
use axum::response::Response;
use laravel::http::{IntoResponse as _, Json, NoContent};
use laravel::prelude::{Authorizable as _, Inject};
use uuid::Uuid;

use crate::AppState;
use crate::actions::ledger::{Movement, MovementQuery, invalid, movements_of, movements_table};
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::LedgerPolicy;
use crate::support::time::to_naive;

/// La prima nota, filtrabile per periodo, entità, conto, tag, centro di costo, tipo e testo; in
/// Excel per il commercialista. Permesso `ledger.manage`.
#[utoipa::path(get, path = "/movements", tag = "ledger", params(MovementQuery), security(("session" = [])),
    responses((status = 200, body = Vec<Movement>)))]
pub async fn index(
    state: Inject<AppState>,
    current: CurrentAccount,
    Query(q): Query<MovementQuery>,
) -> Result<Response, AppError> {
    current.authorize(LedgerPolicy::manage, ()).await?;
    let Some(format) = q.format else {
        let rows = movements_of(&current.tenant.default_locale, &q).await?;
        return Ok(Json(rows).into_response().into_http());
    };
    let table = movements_table(&current.tenant.default_locale, &q).await?;
    let period = match (q.from, q.to) {
        (Some(f), Some(t)) => format!(
            "{} – {}",
            to_naive(f).format("%d/%m/%Y"),
            to_naive(t).format("%d/%m/%Y")
        ),
        _ => String::new(),
    };
    table
        .download(
            format,
            state.pdf_service.as_deref(),
            &format!("Prima nota {period}"),
        )
        .await
}

#[laravel::input]
#[derive(utoipa::ToSchema)]
pub struct MovementRef {
    pub source: String,
    pub source_id: Uuid,
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct ClassifyInput {
    pub movements: Vec<MovementRef>,
    /// Tag da aggiungere.
    #[serde(default)]
    pub add_tag_ids: Vec<Uuid>,
    /// Tag da togliere.
    #[serde(default)]
    pub remove_tag_ids: Vec<Uuid>,
    /// Centro di costo da assegnare; `clear_cost_center` per toglierlo.
    pub cost_center_id: Option<Uuid>,
    #[serde(default)]
    pub clear_cost_center: bool,
}

const SOURCES: &[&str] = &[
    "payment",
    "payment_fee",
    "refund",
    "compensation",
    "expense_claim",
    "expense",
    "cash_entry",
    "cash_transfer",
];

/// Tag e centro di costo su più movimenti insieme. Permesso `ledger.manage`.
#[utoipa::path(post, path = "/movements/classify", tag = "ledger", request_body = ClassifyInput,
    security(("session" = [])), responses((status = 204), (status = 400, body = ErrorBody)))]
pub async fn classify(
    current: CurrentAccount,
    Valid(c): Valid<ClassifyInput>,
) -> laravel::Result<NoContent> {
    if c.movements
        .iter()
        .any(|m| !SOURCES.contains(&m.source.as_str()))
    {
        return Err(invalid("origine del movimento").into());
    }
    let sources: Vec<&str> = c.movements.iter().map(|m| m.source.as_str()).collect();
    let ids: Vec<Uuid> = c.movements.iter().map(|m| m.source_id).collect();
    current.authorize(LedgerPolicy::manage, ()).await?;
    // SQL: tag per movimento in una sola istruzione da tre array (`unnest`)
    crate::sql::query(
        "insert into tag_link (tag_id, source, source_id)
         select t, m.source, m.source_id from unnest($1::uuid[]) t, unnest($2::text[], $3::uuid[]) m(source, source_id)
         on conflict do nothing",
    )
    .bind(&c.add_tag_ids)
    .bind(&sources)
    .bind(&ids).exec()
    .await?;
    // SQL: come sopra
    crate::sql::query(
        "delete from tag_link l using unnest($2::text[], $3::uuid[]) m(source, source_id)
         where l.tag_id = any($1) and l.source = m.source and l.source_id = m.source_id",
    )
    .bind(&c.remove_tag_ids)
    .bind(&sources)
    .bind(&ids)
    .exec()
    .await?;
    if c.clear_cost_center || c.cost_center_id.is_some() {
        // SQL: come sopra
        crate::sql::query(
            "delete from cost_center_link l using unnest($1::text[], $2::uuid[]) m(source, source_id)
             where l.source = m.source and l.source_id = m.source_id",
        )
        .bind(&sources)
        .bind(&ids).exec()
        .await?;
    }
    if let Some(cc) = c.cost_center_id {
        // SQL: come sopra
        crate::sql::query(
            "insert into cost_center_link (source, source_id, cost_center_id)
             select m.source, m.source_id, $3 from unnest($1::text[], $2::uuid[]) m(source, source_id)",
        )
        .bind(&sources)
        .bind(&ids)
        .bind(cc).exec()
        .await?;
    }
    Ok(NoContent)
}

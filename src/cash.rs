//! Chiusura di cassa per operatore (analisi M7): ogni operatore vede i contanti che ha incassato
//! per un'entità dall'ultima chiusura, conta la cassa e la chiude; la differenza resta nello storico.
//! Un incasso in contanti entra in una chiusura sola.

use crate::State;
use axum::Json;
use axum::extract::Query;
use axum::http::StatusCode;
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::PAYMENT_RECORD;

#[derive(Deserialize, utoipa::IntoParams)]
pub struct EntityQuery {
    pub legal_entity_id: Uuid,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct CashPayment {
    pub id: Uuid,
    pub received_on: Option<NaiveDate>,
    pub amount_cents: i64,
    pub payer_name: Option<String>,
    pub receipt_number: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct OpenCash {
    pub payments: Vec<CashPayment>,
    /// Rimborsi in contanti fatti dall'operatore e non ancora chiusi: escono dalla cassa.
    pub refunds_cents: i64,
    /// Incassato meno rimborsato: i contanti che devono esserci.
    pub expected_cents: i64,
}

const OPEN: &str = "from payment p
     left join person pe on pe.tenant_id = p.tenant_id and pe.id = p.payer_person_id
     left join fiscal_document d on d.tenant_id = p.tenant_id and d.payment_id = p.id and d.kind in ('receipt', 'donation_receipt') and not exists (select 1 from fiscal_document r where r.tenant_id = d.tenant_id and r.related_document_id = d.id and r.kind = 'receipt')
     where p.method = 'cash' and p.status = 'succeeded' and p.cash_closing_id is null
       and p.recorded_by_account_id = $1 and p.legal_entity_id = $2";

/// I rimborsi in contanti dell'operatore per l'entità, non ancora in una chiusura.
const OPEN_REFUNDS: &str =
    "from refund r join payment p on p.tenant_id = r.tenant_id and p.id = r.payment_id
     where r.method = 'cash' and r.cash_closing_id is null
       and r.created_by_account_id = $1 and p.legal_entity_id = $2";

/// Contanti incassati dall'operatore per l'entità e non ancora chiusi. Permesso `payment.record`.
#[utoipa::path(get, path = "/cash/open", tag = "money", params(EntityQuery), security(("session" = [])),
    responses((status = 200, body = OpenCash)))]
pub async fn open(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<EntityQuery>,
) -> Result<Json<OpenCash>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let payments: Vec<CashPayment> = sqlx::query_as(&format!(
        "select p.id, p.received_on, p.amount_cents, pe.first_name || ' ' || pe.last_name as payer_name,
                d.year || '/' || lpad(d.number::text, 4, '0') as receipt_number
         {OPEN} order by p.created_at"
    ))
    .bind(current.id)
    .bind(q.legal_entity_id)
    .fetch_all(&mut *tx)
    .await?;
    let refunds_cents: i64 = sqlx::query_scalar(&format!(
        "select coalesce(sum(r.amount_cents), 0)::bigint {OPEN_REFUNDS}"
    ))
    .bind(current.id)
    .bind(q.legal_entity_id)
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(OpenCash {
        expected_cents: payments.iter().map(|p| p.amount_cents).sum::<i64>() - refunds_cents,
        refunds_cents,
        payments,
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ClosingInput {
    pub legal_entity_id: Uuid,
    /// Contanti contati in cassa.
    pub counted_cents: i64,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct CashClosing {
    pub id: Uuid,
    pub operator: String,
    pub expected_cents: i64,
    pub counted_cents: i64,
    /// Contato meno atteso: negativo = mancano soldi.
    pub difference_cents: i64,
    pub payments: i32,
    pub note: Option<String>,
    pub closed_at: DateTime<Utc>,
}

/// Chiude la cassa dell'operatore per l'entità: tutti i contanti aperti, il contato e la
/// differenza. Una differenza vuole una nota. Permesso `payment.record`.
#[utoipa::path(post, path = "/cash/closings", tag = "money", request_body = ClosingInput, security(("session" = [])),
    responses((status = 201, body = CashClosing), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)")))]
pub async fn close(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(c): Json<ClosingInput>,
) -> Result<(StatusCode, Json<CashClosing>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let ids: Vec<(Uuid, i64)> = sqlx::query_as(&format!(
        "select p.id, p.amount_cents {OPEN} for update of p"
    ))
    .bind(current.id)
    .bind(c.legal_entity_id)
    .fetch_all(&mut *tx)
    .await?;
    let refunds: Vec<(Uuid, i64)> = sqlx::query_as(&format!(
        "select r.id, r.amount_cents {OPEN_REFUNDS} for update of r"
    ))
    .bind(current.id)
    .bind(c.legal_entity_id)
    .fetch_all(&mut *tx)
    .await?;
    let expected: i64 =
        ids.iter().map(|(_, a)| a).sum::<i64>() - refunds.iter().map(|(_, a)| a).sum::<i64>();
    let note = c.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    if c.counted_cents < 0 || (c.counted_cents != expected && note.is_none()) {
        return Err(AppError::PaymentInvalid(
            "con una differenza serve una nota".into(),
        ));
    }
    let id: Uuid = sqlx::query_scalar(
        "insert into cash_closing (legal_entity_id, account_id, expected_cents, counted_cents, payments, note)
         values ($1, $2, $3, $4, $5, $6) returning id",
    )
    .bind(c.legal_entity_id)
    .bind(current.id)
    .bind(expected)
    .bind(c.counted_cents)
    .bind(ids.len() as i32)
    .bind(note)
    .fetch_one(&mut *tx)
    .await?;
    let payment_ids: Vec<Uuid> = ids.iter().map(|(p, _)| *p).collect();
    sqlx::query("update payment set cash_closing_id = $1 where id = any($2)")
        .bind(id)
        .bind(&payment_ids)
        .execute(&mut *tx)
        .await?;
    let refund_ids: Vec<Uuid> = refunds.iter().map(|(r, _)| *r).collect();
    sqlx::query("update refund set cash_closing_id = $1 where id = any($2)")
        .bind(id)
        .bind(&refund_ids)
        .execute(&mut *tx)
        .await?;
    let closing = sqlx::query_as(&format!("{CLOSINGS} where c.id = $1"))
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(closing)))
}

const CLOSINGS: &str =
    "select c.id, coalesce(pe.first_name || ' ' || pe.last_name, a.email) as operator,
        c.expected_cents, c.counted_cents, c.counted_cents - c.expected_cents as difference_cents,
        c.payments, c.note, c.closed_at
     from cash_closing c
     join account a on a.tenant_id = c.tenant_id and a.id = c.account_id
     left join person pe on pe.tenant_id = a.tenant_id and pe.id = a.person_id";

/// Chiusure di cassa dell'entità, di tutti gli operatori, dalle più recenti. Permesso `payment.record`.
#[utoipa::path(get, path = "/cash/closings", tag = "money", params(EntityQuery), security(("session" = [])),
    responses((status = 200, body = Vec<CashClosing>)))]
pub async fn closings(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<EntityQuery>,
) -> Result<Json<Vec<CashClosing>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let rows = sqlx::query_as(&format!(
        "{CLOSINGS} where c.legal_entity_id = $1 order by c.closed_at desc limit 200"
    ))
    .bind(q.legal_entity_id)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

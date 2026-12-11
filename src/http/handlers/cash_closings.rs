//! Chiusura di cassa per operatore (analisi M7): ogni operatore vede i contanti che ha incassato
//! per un'entità dall'ultima chiusura, conta la cassa e la chiude; la differenza resta nello storico.
//! Un incasso in contanti entra in una chiusura sola.

use crate::http::Query;
use crate::http::Valid;
use crate::sql::Fetch as _;
use chrono::{DateTime, NaiveDate, Utc};
use laravel::http::{Created, Json};
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use laravel::model::{create, update};

use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};
use crate::pagination::PageQuery;
use crate::support::time::to_naive;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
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
pub async fn pending(
    current: CurrentAccount,
    Query(q): Query<EntityQuery>,
) -> laravel::Result<Json<OpenCash>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    // SQL: incassi aperti con chi paga e la ricevuta in vigore (condizioni condivise con la chiusura)
    let payments: Vec<CashPayment> = crate::sql::query_built(&format!(
        "select p.id, p.received_on, p.amount_cents, pe.first_name || ' ' || pe.last_name as payer_name,
                d.year || '/' || lpad(d.number::text, greatest(4, length(d.number::text)), '0') as receipt_number
         {OPEN} order by p.created_at"
    ))
    .bind(current.id)
    .bind(q.legal_entity_id).all()
    .await?;
    // SQL: come sopra, coi rimborsi
    let refunds_cents: i64 = crate::sql::query_built(&format!(
        "select coalesce(sum(r.amount_cents), 0)::bigint {OPEN_REFUNDS}"
    ))
    .bind(current.id)
    .bind(q.legal_entity_id)
    .scalar_one()
    .await?;
    Ok(Json(OpenCash {
        expected_cents: payments.iter().map(|p| p.amount_cents).sum::<i64>() - refunds_cents,
        refunds_cents,
        payments,
    }))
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
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub closed_at: DateTime<Utc>,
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
    // SQL: lucchetto (`for update of p`) sugli incassi aperti, con le condizioni condivise
    let ids: Vec<(Uuid, i64)> = crate::sql::query_built(&format!(
        "select p.id, p.amount_cents {OPEN} for update of p"
    ))
    .bind(current.id)
    .bind(c.legal_entity_id)
    .all()
    .await?;
    // SQL: come sopra, sui rimborsi
    let refunds: Vec<(Uuid, i64)> = crate::sql::query_built(&format!(
        "select r.id, r.amount_cents {OPEN_REFUNDS} for update of r"
    ))
    .bind(current.id)
    .bind(c.legal_entity_id)
    .all()
    .await?;
    let expected: i64 =
        ids.iter().map(|(_, a)| a).sum::<i64>() - refunds.iter().map(|(_, a)| a).sum::<i64>();
    let note = c.note.as_deref().map(str::trim).filter(|n| !n.is_empty());
    if c.counted_cents < 0 || (c.counted_cents != expected && note.is_none()) {
        return Err(AppError::PaymentInvalid("con una differenza serve una nota".into()).into());
    }
    let id = create!(models::CashClosing {
        legal_entity_id: c.legal_entity_id,
        account_id: current.id,
        expected_cents: expected,
        counted_cents: c.counted_cents,
        payments: ids.len() as i32,
        note: note.map(str::to_owned),
    })
    .await?
    .id;
    let payment_ids: Vec<Uuid> = ids.iter().map(|(p, _)| *p).collect();
    update!(models::Payment::query().filter(models::Payment::id.is_in(payment_ids)) {
        cash_closing_id: id,
    })
    .await?;
    let refund_ids: Vec<Uuid> = refunds.iter().map(|(r, _)| *r).collect();
    update!(models::Refund::query().filter(models::Refund::id.is_in(refund_ids)) {
        cash_closing_id: id,
    })
    .await?;
    // SQL: la chiusura con il nome dell'operatore (join con account e persona)
    let closing = crate::sql::query_built(&format!("{CLOSINGS} where c.id = $1"))
        .bind(id)
        .one()
        .await?;
    Ok(Created(closing))
}

const CLOSINGS: &str =
    "select c.id, coalesce(pe.first_name || ' ' || pe.last_name, a.email) as operator,
        c.expected_cents, c.counted_cents, c.counted_cents - c.expected_cents as difference_cents,
        c.payments, c.note, c.closed_at
     from cash_closing c
     join account a on a.tenant_id = c.tenant_id and a.id = c.account_id
     left join person pe on pe.tenant_id = a.tenant_id and pe.id = a.person_id";

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ClosingsQuery {
    pub legal_entity_id: Uuid,
    /// Chiuse dal giorno (ora italiana).
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    /// Chiuse fino al giorno.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
    /// Solo le chiusure di questo operatore (`CashClosing.operator`).
    #[param(nullable)]
    pub operator: Option<String>,
    /// Con (`true`) o senza differenza fra contato e atteso.
    #[param(nullable)]
    pub difference: Option<bool>,
    /// Testo cercato in operatore e nota.
    #[param(nullable)]
    pub q: Option<String>,
    /// `closed_at` (predefinito `-closed_at`), `operator`, `expected`, `counted`; `-` per l'inverso.
    #[param(nullable)]
    pub sort: Option<String>,
}

/// Una pagina dello storico delle chiusure.
#[derive(Serialize, utoipa::ToSchema)]
pub struct ClosingPage {
    pub items: Vec<CashClosing>,
    /// Chiusure in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// Gli operatori che hanno chiuso la cassa dell'entità, per il filtro.
    pub operators: Vec<String>,
}

#[derive(sqlx::FromRow)]
struct CountedClosing {
    #[sqlx(flatten)]
    row: CashClosing,
    total: i64,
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
    let order = crate::actions::ledger::order_by(
        q.sort.as_deref(),
        "-closed_at",
        &[
            ("closed_at", "c.closed_at"),
            (
                "operator",
                "lower(coalesce(pe.first_name || ' ' || pe.last_name, a.email))",
            ),
            ("expected", "c.expected_cents"),
            ("counted", "c.counted_cents"),
        ],
        "c.id",
    )?;
    let day = "((c.closed_at at time zone 'UTC') at time zone 'Europe/Rome')::date";
    // SQL: come sopra, per entità, con filtri facoltativi e conteggio a finestra; l'ordine viene
    // dall'elenco ammesso di `order_by`
    let (rows, total) = page
        .fetch(
            |limit, offset| {
                crate::sql::query_built(&format!(
                    "{} where c.legal_entity_id = $1
           and ($2::date is null or {day} >= $2)
           and ($3::date is null or {day} <= $3)
           and ($4::text is null or coalesce(pe.first_name || ' ' || pe.last_name, a.email) = $4)
           and ($5::bool is null or $5 = (c.counted_cents <> c.expected_cents))
           and concat_ws(' ', pe.first_name, pe.last_name, a.email, c.note) ilike all($6::text[])
         order by {order} limit $7 offset $8",
                    CLOSINGS.replacen("select ", "select count(*) over () as total, ", 1)
                ))
                .bind(q.legal_entity_id)
                .bind(q.from.map(to_naive))
                .bind(q.to.map(to_naive))
                .bind(q.operator.as_deref().filter(|o| !o.is_empty()))
                .bind(q.difference)
                .bind(crate::actions::persons::search_words(q.q.as_deref()))
                .bind(limit)
                .bind(offset)
            },
            |r: &CountedClosing| r.total,
        )
        .await?;
    // SQL: gli operatori dell'entità
    let operators: Vec<String> = crate::sql::query(
        "select distinct coalesce(pe.first_name || ' ' || pe.last_name, a.email) as o
         from cash_closing c
         join account a on a.tenant_id = c.tenant_id and a.id = c.account_id
         left join person pe on pe.tenant_id = a.tenant_id and pe.id = a.person_id
         where c.legal_entity_id = $1 order by o",
    )
    .bind(q.legal_entity_id)
    .scalar_all()
    .await?;
    Ok(Json(ClosingPage {
        items: rows.into_iter().map(|r| r.row).collect(),
        total,
        page: page.page(),
        per_page: page.per_page(),
        operators,
    }))
}

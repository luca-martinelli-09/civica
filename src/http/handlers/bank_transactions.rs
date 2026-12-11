//! Riconciliazione bancaria (analisi M7). L'estratto conto (CSV o XLSX della banca) si importa su
//! un conto bancario dell'entità: i movimenti già visti su quel conto si saltano (impronta di data,
//! importo e descrizione). Ogni entrata si abbina da sola a un bonifico già registrato con lo stesso
//! importo e una data vicina; se non c'è, si propone la rata aperta con lo stesso residuo e il
//! cognome nella causale, e la segreteria conferma (`bank_transaction_matches`). Le altre righe si
//! assegnano a mano (`bank_transaction_assignments`).

use crate::http::Query;
use crate::sql::Fetch as _;
use axum::body::Bytes;
use chrono::NaiveDate;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Params};
use serde::Serialize;
use uuid::Uuid;

use laravel::db::{self, col};

use crate::actions::bank::parse_amount;
use crate::actions::persons::like_escape;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::PaymentPolicy;
use crate::pagination::PageQuery;
use crate::support::time::to_naive;
use crate::tabular::{Cell, parse_date, read};

fn cell_text(c: Option<&Cell>) -> String {
    match c {
        Some(Cell::Text(t)) => t.clone(),
        Some(Cell::Date(d)) => d.to_string(),
        _ => String::new(),
    }
}

/// Colonne riconosciute dalle intestazioni: data, importo (o entrate e uscite), descrizione,
/// controparte.
struct Columns {
    date: usize,
    amount: Option<usize>,
    credit: Option<usize>,
    debit: Option<usize>,
    description: Option<usize>,
    counterparty: Option<usize>,
}

fn columns(headers: &[String]) -> Option<Columns> {
    let find = |words: &[&str]| {
        headers
            .iter()
            .position(|h| words.iter().any(|w| h.to_lowercase().contains(w)))
    };
    Some(Columns {
        date: find(&["data", "date"])?,
        amount: find(&["importo", "amount"]),
        credit: find(&["entrate", "avere", "accrediti"]),
        debit: find(&["uscite", "dare", "addebiti"]),
        description: find(&["descrizione", "causale", "description"]),
        counterparty: find(&["controparte", "ordinante", "beneficiario"]),
    })
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ImportQuery {
    /// Conto bancario (`cash_account` di tipo `bank`).
    pub cash_account_id: Uuid,
}

/// L'entità di un conto bancario.
pub(crate) async fn bank_entity(account: Uuid) -> Result<Uuid, AppError> {
    db::table("cash_account")
        .filter(col("id").eq(account) & col("kind").eq("bank"))
        .value("legal_entity_id")
        .await?
        .ok_or(AppError::NotFound)
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct BankImport {
    pub imported: usize,
    pub duplicates: usize,
    /// Abbinate da sole a un bonifico già registrato.
    pub matched: usize,
}

/// Abbina un'entrata a un bonifico già registrato: stesso importo, stessa entità, data entro una
/// settimana prima o tre giorni dopo, non ancora abbinato.
async fn auto_match(id: Uuid) -> Result<bool, AppError> {
    // SQL: sceglie e abbina l'incasso in una sola istruzione (`update … from` con ordine e limite),
    // così due importazioni insieme non abbinano lo stesso bonifico a due righe
    let done = crate::sql::query(
        "update bank_transaction t set payment_id = p.id, matched_at = now()
         from (select p.id from payment p, bank_transaction b
               where b.id = $1 and p.legal_entity_id = b.legal_entity_id and p.method = 'bank_transfer'
                 and p.status = 'succeeded' and p.amount_cents = b.amount_cents
                 and (p.cash_account_id is null or p.cash_account_id = b.cash_account_id)
                 and p.received_on between b.booked_on - 7 and b.booked_on + 3
                 and not exists (select 1 from bank_transaction x where x.payment_id = p.id)
               order by abs(p.received_on - b.booked_on), p.created_at limit 1) p
         where t.id = $1 and t.payment_id is null and t.amount_cents > 0",
    )
    .bind(id).exec()
    .await?;
    // l'incasso registrato a mano ora sa su quale conto è arrivato
    // SQL: `update … from` con la riga dell'estratto, in una sola istruzione
    crate::sql::query(
        "update payment p set cash_account_id = t.cash_account_id from bank_transaction t
         where t.id = $1 and p.id = t.payment_id and p.cash_account_id is null",
    )
    .bind(id)
    .exec()
    .await?;
    Ok(done > 0)
}

/// Importa un estratto conto su un conto bancario. Permesso `payment.record`.
#[utoipa::path(post, path = "/bank/import", tag = "money", params(ImportQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 200, body = BankImport), (status = 400, body = ErrorBody, description = "`import.unreadable`"),
              (status = 404, body = ErrorBody)))]
pub async fn import(
    current: CurrentAccount,
    Query(q): Query<ImportQuery>,
    body: Bytes,
) -> laravel::Result<Json<BankImport>> {
    // il permesso prima di leggere il file: leggerlo costa
    current.authorize(PaymentPolicy::record, ()).await?;
    let table = read(&body)?;
    let Some((head, rows)) = table.split_first() else {
        return Err(AppError::ImportUnreadable.into());
    };
    let headers: Vec<String> = head.iter().map(|h| cell_text(Some(h))).collect();
    let cols = columns(&headers).ok_or(AppError::ImportUnreadable)?;
    let entity = bank_entity(q.cash_account_id).await?;
    let mut report = BankImport {
        imported: 0,
        duplicates: 0,
        matched: 0,
    };
    // righe uguali nello stesso file (due commissioni da 1,50 lo stesso giorno) sono movimenti
    // distinti: la seconda ha il suo numero nell'impronta, e reimportare il file le ritrova tutte
    let mut seen: std::collections::HashMap<(chrono::NaiveDate, i64, String, Option<String>), i32> =
        Default::default();
    for row in rows {
        let day = match row.get(cols.date) {
            Some(Cell::Date(d)) => Some(*d),
            other => parse_date(&cell_text(other)),
        };
        let amount = match (cols.amount, cols.credit, cols.debit) {
            (Some(a), _, _) => parse_amount(&cell_text(row.get(a))),
            (None, c, d) => c
                .and_then(|c| parse_amount(&cell_text(row.get(c))))
                .filter(|a| *a != 0)
                .or_else(|| {
                    d.and_then(|d| parse_amount(&cell_text(row.get(d))))
                        .map(|a| -a.abs())
                }),
        };
        // righe di saldo, totali e intestazioni ripetute: senza data o importo si saltano
        let (Some(day), Some(amount)) = (day, amount.filter(|a| *a != 0)) else {
            continue;
        };
        let description = cols
            .description
            .map(|i| cell_text(row.get(i)))
            .unwrap_or_default();
        let counterparty = cols
            .counterparty
            .map(|i| cell_text(row.get(i)))
            .filter(|c| !c.is_empty());
        let repeat = seen
            .entry((day, amount, description.clone(), counterparty.clone()))
            .and_modify(|n| *n += 1)
            .or_insert(0);
        let repeat = *repeat;
        // SQL: impronta calcolata dal database e `on conflict do nothing … returning id`
        let id: Option<Uuid> = crate::sql::query(
            "insert into bank_transaction (legal_entity_id, cash_account_id, booked_on, amount_cents, description,
                                           counterparty, fingerprint)
             values ($1, $6, $2, $3, $4, $5, md5($2::text || '|' || $3::text || '|' || $4 || '|' || coalesce($5, '')
                                                 || case when $7 > 0 then '|' || $7 else '' end))
             on conflict (tenant_id, cash_account_id, fingerprint) do nothing returning id",
        )
        .bind(entity)
        .bind(day)
        .bind(amount)
        .bind(&description)
        .bind(&counterparty)
        .bind(q.cash_account_id)
        .bind(repeat).scalar_optional()
        .await?;
        match id {
            Some(id) => {
                report.imported += 1;
                if auto_match(id).await? {
                    report.matched += 1;
                }
            }
            None => report.duplicates += 1,
        }
    }
    Ok(Json(report))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Suggestion {
    /// Residuo della rata.
    pub left_cents: i64,
    pub installment_id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub description: String,
    pub due_date: NaiveDate,
    /// Chi paga di solito: il tutore che paga per un minore, altrimenti la persona.
    pub payer_person_id: Uuid,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct BankTransaction {
    pub id: Uuid,
    pub booked_on: NaiveDate,
    pub amount_cents: i64,
    pub description: String,
    pub counterparty: Option<String>,
    pub payment_id: Option<Uuid>,
    /// Abbinata o assegnata: a un incasso, una spesa, un movimento a mano o un giroconto.
    pub assigned: bool,
    /// Cosa è diventata: chi ha pagato e la ricevuta, la spesa, il giroconto.
    pub matched_label: Option<String>,
    /// Rate aperte con lo stesso residuo e il cognome nella causale.
    pub suggestions: Vec<Suggestion>,
    /// Se nessuna rata basta da sola: le rate più vecchie (anche di persone diverse, come i
    /// fratelli) che insieme fanno l'importo, da abbinare tutte allo stesso incasso.
    pub combined: Vec<Suggestion>,
}

/// Movimento, data, importo, descrizione, controparte, incasso, assegnata, etichetta.
type TransactionRow = (
    Uuid,
    NaiveDate,
    i64,
    String,
    Option<String>,
    Option<Uuid>,
    bool,
    Option<String>,
);

const TRANSACTIONS: &str = "select t.id, t.booked_on, t.amount_cents, t.description, t.counterparty, t.payment_id,
                num_nonnulls(t.payment_id, t.expense_id, t.cash_entry_id, t.cash_transfer_id) > 0,
                case when t.payment_id is not null then
                    coalesce(pe.first_name || ' ' || pe.last_name, '') ||
                    coalesce(' · ricevuta ' || d.year || '/' || lpad(d.number::text, 4, '0'), '')
                     when t.expense_id is not null then 'spesa: ' || e.description
                     when t.cash_entry_id is not null then 'entrata: ' || n.description
                     when t.cash_transfer_id is not null then
                         'giroconto con ' || (select a.name from cash_account a
                                              where a.id in (g.from_cash_account_id, g.to_cash_account_id)
                                                and a.id <> t.cash_account_id) end
         from bank_transaction t
         left join payment p on p.tenant_id = t.tenant_id and p.id = t.payment_id
         left join person pe on pe.tenant_id = p.tenant_id and pe.id = p.payer_person_id
         left join fiscal_document d on d.tenant_id = p.tenant_id and d.payment_id = p.id and d.kind in ('receipt', 'donation_receipt') and not exists (select 1 from fiscal_document r where r.tenant_id = d.tenant_id and r.related_document_id = d.id and r.kind = 'receipt')
         left join expense e on e.tenant_id = t.tenant_id and e.id = t.expense_id
         left join cash_entry n on n.tenant_id = t.tenant_id and n.id = t.cash_entry_id
         left join cash_transfer g on g.tenant_id = t.tenant_id and g.id = t.cash_transfer_id";

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ListQuery {
    pub cash_account_id: Uuid,
    /// Contabilizzate dal giorno.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    /// Contabilizzate fino al giorno.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
    /// Importo minimo in centesimi, entrate e uscite insieme (valore assoluto).
    #[param(nullable)]
    pub amount_min: Option<i64>,
    /// Importo massimo in centesimi (valore assoluto).
    #[param(nullable)]
    pub amount_max: Option<i64>,
    /// `in` entrate, `out` uscite.
    #[param(nullable)]
    pub direction: Option<String>,
    /// Abbinate o assegnate (`true`) o ancora da fare (`false`).
    #[param(nullable)]
    pub assigned: Option<bool>,
    /// Testo cercato in descrizione e controparte.
    #[param(nullable)]
    pub q: Option<String>,
    /// `date` (predefinito `-date`), `description`, `amount`, `match`; `-` davanti per l'inverso.
    #[param(nullable)]
    pub sort: Option<String>,
}

/// Una pagina dell'estratto conto.
#[derive(Serialize, utoipa::ToSchema)]
pub struct BankTransactionPage {
    pub items: Vec<BankTransaction>,
    /// Righe in tutto, con i filtri applicati.
    pub total: i64,
    pub page: u32,
    pub per_page: u32,
    /// Righe del conto ancora da abbinare, senza i filtri.
    pub open: i64,
}

/// Movimenti dell'estratto conto, dai più recenti e a pagine, con le proposte per le entrate da
/// abbinare. Permesso `payment.record`.
#[utoipa::path(get, path = "/bank/transactions", tag = "money", params(ListQuery, PageQuery), security(("session" = [])),
    responses((status = 200, body = BankTransactionPage),
              (status = 400, body = ErrorBody, description = "`request.invalid`: un filtro che non si legge")))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<ListQuery>,
    Query(page): Query<PageQuery>,
) -> laravel::Result<Json<BankTransactionPage>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    crate::actions::ledger::one_of(q.direction.as_deref(), &["in", "out"])?;
    let order = crate::actions::ledger::order_by(
        q.sort.as_deref(),
        "-date",
        &[
            ("date", "t.booked_on"),
            ("description", "lower(t.description)"),
            ("amount", "t.amount_cents"),
            // l'etichetta dell'abbinamento: ottava colonna di `TRANSACTIONS`, nona col conteggio
            ("match", "9"),
        ],
        "t.imported_at desc, t.id",
    )?;
    let entity = bank_entity(q.cash_account_id).await?;
    // SQL: sei join per dire cosa è diventata ogni riga (`TRANSACTIONS`), filtri facoltativi e
    // conteggio a finestra; l'ordine viene dall'elenco ammesso di `order_by`
    let (rows, total) = page
    .fetch(
        |limit, offset| {
    crate::sql::query_built(&format!(
        "{}
         where t.cash_account_id = $1
           and ($2::date is null or t.booked_on >= $2)
           and ($3::date is null or t.booked_on <= $3)
           and ($4::bigint is null or abs(t.amount_cents) >= $4)
           and ($5::bigint is null or abs(t.amount_cents) <= $5)
           and ($6::text is null or ($6 = 'in') = (t.amount_cents > 0))
           and ($7::bool is null or $7 = (num_nonnulls(t.payment_id, t.expense_id, t.cash_entry_id, t.cash_transfer_id) > 0))
           and ($8::text is null or concat_ws(' ', t.description, t.counterparty) ilike '%' || $8 || '%')
         order by {order}
         limit $9 offset $10",
        TRANSACTIONS.replacen("select ", "select count(*) over (), ", 1)
    ))
    .bind(q.cash_account_id)
    .bind(q.from.map(to_naive))
    .bind(q.to.map(to_naive))
    .bind(q.amount_min)
    .bind(q.amount_max)
    .bind(q.direction.as_deref().filter(|d| !d.is_empty()))
    .bind(q.assigned)
    .bind(
        q.q.as_deref()
            .map(|t| like_escape(t.trim()))
            .filter(|t| !t.is_empty()),
    )
    .bind(limit)
    .bind(offset)
        },
        |r: &CountedRow| r.0,
    )
    .await?;
    // SQL: le righe del conto ancora da abbinare
    let open: i64 = crate::sql::query(
        "select count(*) from bank_transaction t where t.cash_account_id = $1
           and num_nonnulls(t.payment_id, t.expense_id, t.cash_entry_id, t.cash_transfer_id) = 0",
    )
    .bind(q.cash_account_id)
    .scalar_one()
    .await?;
    let mut out = vec![];
    for r in rows {
        out.push(described(entity, (r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8)).await?);
    }
    Ok(Json(BankTransactionPage {
        items: out,
        total,
        page: page.page(),
        per_page: page.per_page(),
        open,
    }))
}

/// Il conteggio a finestra e una riga di `TRANSACTIONS`.
type CountedRow = (
    i64,
    Uuid,
    NaiveDate,
    i64,
    String,
    Option<String>,
    Option<Uuid>,
    bool,
    Option<String>,
);

/// Una riga dell'estratto, con le proposte se è un'entrata da abbinare: la pagina
/// dell'abbinamento. Permesso `payment.record`.
#[utoipa::path(get, path = "/bank/transactions/{transaction}", tag = "money",
    params(("transaction" = Uuid, Path)), security(("session" = [])),
    responses((status = 200, body = BankTransaction), (status = 404, body = ErrorBody)))]
pub async fn show(
    current: CurrentAccount,
    Params(id): Params<Uuid>,
) -> laravel::Result<Json<BankTransaction>> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let account: Uuid = db::table("bank_transaction")
        .filter(col("id").eq(id))
        .value("cash_account_id")
        .await?
        .ok_or(AppError::NotFound)?;
    let entity = bank_entity(account).await?;
    // SQL: sei join per dire cosa è diventata la riga (`TRANSACTIONS`)
    let row: TransactionRow = crate::sql::query_built(&format!("{TRANSACTIONS} where t.id = $1"))
        .bind(id)
        .one()
        .await?;
    Ok(Json(described(entity, row).await?))
}

/// La riga con le rate proposte, se è un'entrata non ancora assegnata.
async fn described(entity: Uuid, row: TransactionRow) -> Result<BankTransaction, AppError> {
    let (
        id,
        booked_on,
        amount_cents,
        description,
        counterparty,
        payment_id,
        assigned,
        matched_label,
    ) = row;
    let candidates = if !assigned && amount_cents > 0 {
        candidates(
            entity,
            &format!("{description} {}", counterparty.clone().unwrap_or_default()),
        )
        .await?
    } else {
        vec![]
    };
    let (suggestions, combined) = propose(candidates, amount_cents);
    Ok(BankTransaction {
        id,
        booked_on,
        amount_cents,
        description,
        counterparty,
        payment_id,
        assigned,
        matched_label,
        suggestions,
        combined,
    })
}

/// Le rate col residuo uguale all'importo; se non ce n'è, le più vecchie che sommate lo fanno.
// shortcut: solo il prefisso per scadenza, non ogni sottoinsieme; basta finché si paga dalla più vecchia
fn propose(candidates: Vec<Suggestion>, amount: i64) -> (Vec<Suggestion>, Vec<Suggestion>) {
    if candidates.iter().any(|s| s.left_cents == amount) {
        let single = candidates.into_iter().filter(|s| s.left_cents == amount);
        return (single.take(5).collect(), vec![]);
    }
    let mut total = 0;
    let end = candidates.iter().position(|s| {
        total += s.left_cents;
        total >= amount
    });
    match end {
        Some(end) if total == amount => (vec![], candidates.into_iter().take(end + 1).collect()),
        _ => (vec![], vec![]),
    }
}

/// Rate aperte dell'entità, dalla più vecchia, la cui persona (o un suo tutore che paga) ha il
/// cognome nella causale.
async fn candidates(entity: Uuid, text: &str) -> Result<Vec<Suggestion>, AppError> {
    // SQL: sottoquery sul residuo e sui tutori col cognome nella causale (`ilike`)
    Ok(crate::sql::query(
        "select * from (
             select i.id as installment_id, c.person_id, pe.first_name || ' ' || pe.last_name as person_name,
                    c.description, i.due_date,
                    coalesce((select g.guardian_id from guardianship g join person gp on gp.tenant_id = g.tenant_id and gp.id = g.guardian_id
                              where g.ward_id = c.person_id and g.can_pay and g.valid_to is null
                                and $2 ilike '%' || gp.last_name || '%' limit 1), c.person_id) as payer_person_id,
                    (i.amount_cents - coalesce((select sum(pa.amount_cents) from payment_allocation pa
                                                join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                                                where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0))::bigint as left_cents
             from installment i
             join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
             join person pe on pe.tenant_id = c.tenant_id and pe.id = c.person_id
             where c.legal_entity_id = $1 and i.cancelled_at is null and c.cancelled_at is null
               and ($2 ilike '%' || pe.last_name || '%'
                    or exists (select 1 from guardianship g join person gp on gp.tenant_id = g.tenant_id and gp.id = g.guardian_id
                               where g.ward_id = c.person_id and g.valid_to is null and $2 ilike '%' || gp.last_name || '%'))
         ) s where s.left_cents > 0 order by s.due_date, s.person_name limit 30",
    )
    .bind(entity)
    .bind(text).all()
    .await?)
}

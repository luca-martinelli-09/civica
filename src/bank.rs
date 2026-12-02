//! Riconciliazione bancaria (analisi M7). L'estratto conto (CSV o XLSX della banca) si importa su
//! un conto bancario dell'entità: i movimenti già visti su quel conto si saltano (impronta di data,
//! importo e descrizione). Ogni entrata
//! si abbina da sola a un bonifico già registrato con lo stesso importo e una data vicina; se non
//! c'è, si propone la rata aperta con lo stesso residuo e il cognome nella causale, e la segreteria
//! conferma: nasce l'incasso, ripartito e con la sua ricevuta. Le altre righe si assegnano a mano
//! (`bank_assign`).

use crate::State;
use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query};
use axum::http::HeaderMap;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::PAYMENT_RECORD;
use crate::tabular::{Cell, parse_date, read};

/// Importo scritto dalla banca: `1.234,56`, `-12,00`, `1234.56`, `1.500`, con o senza `€`. Il
/// separatore dei decimali è l'ultimo `,` o `.` con una o due cifre dopo; gli altri sono migliaia.
pub fn parse_amount(text: &str) -> Option<i64> {
    let t: String = text
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '€')
        .collect();
    let (negative, t) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t.strip_prefix('+').unwrap_or(&t)),
    };
    let decimal = t
        .rfind([',', '.'])
        .filter(|&i| (1..=2).contains(&(t.len() - i - 1)));
    let (whole, fraction) = decimal.map_or((t, ""), |i| (&t[..i], &t[i + 1..]));
    let whole: String = whole.chars().filter(|c| !matches!(c, '.' | ',')).collect();
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if (whole.is_empty() && fraction.is_empty()) || !digits(&whole) || !digits(fraction) {
        return None;
    }
    let euros: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let cents: i64 = format!("{fraction:0<2}").parse().ok()?;
    let value = euros.checked_mul(100)?.checked_add(cents)?;
    Some(if negative { -value } else { value })
}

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

#[derive(Deserialize, utoipa::IntoParams)]
pub struct ImportQuery {
    /// Conto bancario (`cash_account` di tipo `bank`).
    pub cash_account_id: Uuid,
}

/// L'entità di un conto bancario.
pub(crate) async fn bank_entity(conn: &mut PgConnection, account: Uuid) -> Result<Uuid, AppError> {
    sqlx::query_scalar("select legal_entity_id from cash_account where id = $1 and kind = 'bank'")
        .bind(account)
        .fetch_optional(conn)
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
async fn auto_match(conn: &mut PgConnection, id: Uuid) -> Result<bool, AppError> {
    let done = sqlx::query(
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
    .bind(id)
    .execute(&mut *conn)
    .await?;
    // l'incasso registrato a mano ora sa su quale conto è arrivato
    sqlx::query(
        "update payment p set cash_account_id = t.cash_account_id from bank_transaction t
         where t.id = $1 and p.id = t.payment_id and p.cash_account_id is null",
    )
    .bind(id)
    .execute(&mut *conn)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Importa un estratto conto su un conto bancario. Permesso `payment.record`.
#[utoipa::path(post, path = "/bank/import", tag = "money", params(ImportQuery),
    request_body(content = Vec<u8>, content_type = "application/octet-stream"), security(("session" = [])),
    responses((status = 200, body = BankImport), (status = 400, body = ErrorBody, description = "`import.unreadable`"),
              (status = 404, body = ErrorBody)))]
pub async fn import(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<ImportQuery>,
    body: Bytes,
) -> Result<Json<BankImport>, AppError> {
    // il permesso prima di leggere il file: leggerlo costa
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let table = read(&body)?;
    let Some((head, rows)) = table.split_first() else {
        return Err(AppError::ImportUnreadable);
    };
    let headers: Vec<String> = head.iter().map(|h| cell_text(Some(h))).collect();
    let cols = columns(&headers).ok_or(AppError::ImportUnreadable)?;
    let entity = bank_entity(&mut tx, q.cash_account_id).await?;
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
        let id: Option<Uuid> = sqlx::query_scalar(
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
        .bind(repeat)
        .fetch_optional(&mut *tx)
        .await?;
        match id {
            Some(id) => {
                report.imported += 1;
                if auto_match(&mut tx, id).await? {
                    report.matched += 1;
                }
            }
            None => report.duplicates += 1,
        }
    }
    tx.commit().await?;
    Ok(Json(report))
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct BankAccount {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    /// `bank` o `cash`.
    pub kind: String,
    pub name: String,
}

/// Conti attivi delle entità: le banche dove importare l'estratto e tutti i conti per i
/// giroconti. Permesso `payment.record`.
#[utoipa::path(get, path = "/bank/accounts", tag = "money", security(("session" = [])),
    responses((status = 200, body = Vec<BankAccount>)))]
pub async fn accounts(
    State(state): State<AppState>,
    current: CurrentAccount,
) -> Result<Json<Vec<BankAccount>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let rows = sqlx::query_as(
        "select id, legal_entity_id, kind, name from cash_account where active order by kind, name",
    )
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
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

#[derive(Deserialize, utoipa::IntoParams)]
pub struct ListQuery {
    pub cash_account_id: Uuid,
}

/// Movimenti dell'estratto conto, dai più recenti, con le proposte per le entrate da abbinare.
/// Permesso `payment.record`.
#[utoipa::path(get, path = "/bank/transactions", tag = "money", params(ListQuery), security(("session" = [])),
    responses((status = 200, body = Vec<BankTransaction>)))]
pub async fn list(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<ListQuery>,
) -> Result<Json<Vec<BankTransaction>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let entity = bank_entity(&mut tx, q.cash_account_id).await?;
    let rows: Vec<TransactionRow> = sqlx::query_as(
        "select t.id, t.booked_on, t.amount_cents, t.description, t.counterparty, t.payment_id,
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
         left join cash_transfer g on g.tenant_id = t.tenant_id and g.id = t.cash_transfer_id
         where t.cash_account_id = $1 order by t.booked_on desc, t.imported_at desc limit 300",
    )
    .bind(q.cash_account_id)
    .fetch_all(&mut *tx)
    .await?;
    let mut out = vec![];
    for (
        id,
        booked_on,
        amount_cents,
        description,
        counterparty,
        payment_id,
        assigned,
        matched_label,
    ) in rows
    {
        let candidates = if !assigned && amount_cents > 0 {
            candidates(
                &mut tx,
                entity,
                &format!("{description} {}", counterparty.clone().unwrap_or_default()),
            )
            .await?
        } else {
            vec![]
        };
        let (suggestions, combined) = propose(candidates, amount_cents);
        out.push(BankTransaction {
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
        });
    }
    tx.commit().await?;
    Ok(Json(out))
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
async fn candidates(
    conn: &mut PgConnection,
    entity: Uuid,
    text: &str,
) -> Result<Vec<Suggestion>, AppError> {
    Ok(sqlx::query_as(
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
    .bind(text)
    .fetch_all(conn)
    .await?)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct MatchInput {
    pub installment_ids: Vec<Uuid>,
    pub payer_person_id: Uuid,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Matched {
    pub payment_id: Uuid,
    pub receipt: Option<crate::receipts::Receipt>,
}

/// Abbina un'entrata alle rate scelte: nasce l'incasso col bonifico, ripartito e con la ricevuta.
/// Permesso `payment.record`.
#[utoipa::path(post, path = "/bank/transactions/{id}/match", tag = "money", params(("id" = Uuid, Path)),
    request_body = MatchInput, security(("session" = [])),
    responses((status = 201, body = Matched), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)")))]
pub async fn confirm(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(m): Json<MatchInput>,
) -> Result<(axum::http::StatusCode, Json<Matched>), AppError> {
    let invalid = |d: &str| AppError::PaymentInvalid(d.into());
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let (entity, account, booked_on, amount, matched): (Uuid, Uuid, NaiveDate, i64, bool) =
        sqlx::query_as(
            "select legal_entity_id, cash_account_id, booked_on, amount_cents,
                num_nonnulls(payment_id, expense_id, cash_entry_id, cash_transfer_id) > 0
         from bank_transaction where id = $1 for update",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    if matched || amount <= 0 {
        return Err(invalid("movimento già abbinato o in uscita"));
    }
    let open: Vec<(Uuid, i64)> = sqlx::query_as(
        "select i.id,
                i.amount_cents - coalesce((select sum(pa.amount_cents) from payment_allocation pa
                                           join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                                           where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0)::bigint
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where i.id = any($1) and c.legal_entity_id = $2 and i.cancelled_at is null
         order by i.due_date for update of i",
    )
    .bind(&m.installment_ids)
    .bind(entity)
    .fetch_all(&mut *tx)
    .await?;
    if open.is_empty() || open.len() != m.installment_ids.len() {
        return Err(invalid("rate dell'entità"));
    }
    let parts = crate::payments::allocate(amount, &open).map_err(AppError::PaymentInvalid)?;
    let payment: Uuid = sqlx::query_scalar(
        "insert into payment (legal_entity_id, payer_person_id, method, amount_cents, status, received_on,
                              recorded_by_account_id, note, cash_account_id)
         values ($1, $2, 'bank_transfer', $3, 'succeeded', $4, $5, 'Da estratto conto', $6) returning id",
    )
    .bind(entity)
    .bind(m.payer_person_id)
    .bind(amount)
    .bind(booked_on)
    .bind(current.id)
    .bind(account)
    .fetch_one(&mut *tx)
    .await?;
    for (installment, part) in &parts {
        sqlx::query("insert into payment_allocation (payment_id, installment_id, amount_cents) values ($1, $2, $3)")
            .bind(payment)
            .bind(installment)
            .bind(part)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("update bank_transaction set payment_id = $2, matched_at = now() where id = $1")
        .bind(id)
        .bind(payment)
        .execute(&mut *tx)
        .await?;
    let origin = crate::recovery::origin(&headers, state.secure_cookies);
    let receipt = crate::receipts::issue(&mut tx, &current.tenant, payment, &origin).await?;
    crate::membership_fees::confirm_paid(&mut tx, payment).await?;
    tx.commit().await?;
    Ok((
        axum::http::StatusCode::CREATED,
        Json(Matched {
            payment_id: payment,
            receipt: Some(receipt),
        }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn importi_della_banca() {
        assert_eq!(parse_amount("1.234,56"), Some(123_456));
        assert_eq!(parse_amount("-12,00 €"), Some(-1_200));
        assert_eq!(parse_amount("1234.5"), Some(123_450));
        assert_eq!(parse_amount("1,234.56"), Some(123_456));
        assert_eq!(
            parse_amount("1.500"),
            Some(150_000),
            "migliaia senza decimali"
        );
        assert_eq!(parse_amount("1.234.567"), Some(123_456_700));
        assert_eq!(parse_amount("12,5"), Some(1_250));
        assert_eq!(parse_amount("SALDO"), None);
        assert_eq!(parse_amount(""), None);
    }
}

//! Righe dell'estratto conto assegnate a mano, quando non c'è una rata aperta da abbinare: ogni
//! riga diventa il movimento che è davvero.
//! - Un'entrata può diventare una quota nuova di una persona (un corso, la scuola di musica…) o la
//!   quota associativa di un socio, che ne rinnova il periodo dal giorno del bonifico. In entrambi
//!   i casi nasce l'incasso con la ricevuta.
//! - Un'uscita può diventare una spesa.
//! - Qualsiasi riga può diventare un movimento a mano (interessi, commissioni, contributi senza
//!   ricevuta) o un giroconto con un altro conto.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::membership::{self, Duration};
use crate::permissions::{LEDGER_MANAGE, MEMBERSHIP_ADMIT, PAYMENT_RECORD};
use crate::receipts::Receipt;

#[derive(Deserialize, utoipa::ToSchema)]
pub struct AssignInput {
    /// `charge` (quota nuova di una persona), `membership` (quota associativa di un socio),
    /// `entry` (movimento a mano), `expense` (spesa, solo per le uscite), `transfer` (giroconto).
    pub kind: String,
    /// Per `charge`: a chi si riferisce la quota.
    pub person_id: Option<Uuid>,
    /// Per `charge` e `membership`: chi paga, se non è la persona (il genitore).
    pub payer_person_id: Option<Uuid>,
    /// Per `membership`.
    pub membership_id: Option<Uuid>,
    /// Per `charge`, `entry` ed `expense`; per `charge` finisce sulla ricevuta.
    pub description: Option<String>,
    /// Per `charge`: il codice della categoria d'entrata, che porta la natura fiscale.
    pub revenue_category: Option<String>,
    /// Per `charge`: la sezione (centro di costo).
    pub section_id: Option<Uuid>,
    /// Per `expense`: il fornitore, come testo o come organizzazione.
    pub supplier: Option<String>,
    pub organization_id: Option<Uuid>,
    /// Per `entry` ed `expense`: un'etichetta della prima nota.
    pub tag_id: Option<Uuid>,
    /// Per `transfer`: l'altro conto della stessa entità.
    pub other_account_id: Option<Uuid>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Assigned {
    pub payment_id: Option<Uuid>,
    pub receipt: Option<Receipt>,
}

/// La riga dell'estratto conto da assegnare.
struct Row {
    id: Uuid,
    entity: Uuid,
    account: Uuid,
    booked_on: NaiveDate,
    amount: i64,
}

fn text(value: &Option<String>, what: &str) -> Result<String, AppError> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty() && t.chars().count() <= 500)
        .map(str::to_owned)
        .ok_or_else(|| AppError::PaymentInvalid(what.into()))
}

/// Assegna una riga dell'estratto conto. Permessi: `payment.record` per le quote (anche
/// `membership.admit` per i soci), `ledger.manage` per movimenti, spese e giroconti.
#[utoipa::path(post, path = "/bank/transactions/{id}/assign", tag = "money", params(("id" = Uuid, Path)),
    request_body = AssignInput, security(("session" = [])),
    responses((status = 201, body = Assigned),
              (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn assign(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(a): Json<AssignInput>,
) -> Result<(StatusCode, Json<Assigned>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    let (entity, account, booked_on, amount, assigned): (Uuid, Uuid, NaiveDate, i64, bool) =
        sqlx::query_as(
            "select legal_entity_id, cash_account_id, booked_on, amount_cents,
                    num_nonnulls(payment_id, expense_id, cash_entry_id, cash_transfer_id) > 0
             from bank_transaction where id = $1 for update",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(AppError::NotFound)?;
    if assigned {
        return Err(AppError::PaymentInvalid("movimento già abbinato".into()));
    }
    let row = Row {
        id,
        entity,
        account,
        booked_on,
        amount,
    };
    let mut out = Assigned {
        payment_id: None,
        receipt: None,
    };
    match a.kind.as_str() {
        "charge" | "membership" => {
            current.require(&mut tx, PAYMENT_RECORD).await?;
            if amount <= 0 {
                return Err(AppError::PaymentInvalid(
                    "una quota si paga con un'entrata".into(),
                ));
            }
            let payment = if a.kind == "charge" {
                let person = a
                    .person_id
                    .ok_or_else(|| AppError::PaymentInvalid("persona".into()))?;
                let description = text(&a.description, "descrizione della quota")?;
                let (category, nature): (Option<Uuid>, String) = match &a.revenue_category {
                    Some(code) => sqlx::query_as::<_, (Uuid, String)>(
                        "select id, revenue_nature_code from revenue_category where code = $1",
                    )
                    .bind(code)
                    .fetch_optional(&mut *tx)
                    .await?
                    .map(|(id, nature)| (Some(id), nature))
                    .ok_or(AppError::NotFound)?,
                    None => (None, "specific_consideration".into()),
                };
                let charge = NewCharge {
                    person,
                    payer: a.payer_person_id.unwrap_or(person),
                    description: &description,
                    section: a.section_id,
                    category,
                    nature: &nature,
                };
                pay(&mut tx, &current, &row, &charge).await?
            } else {
                current.require(&mut tx, MEMBERSHIP_ADMIT).await?;
                let membership = a
                    .membership_id
                    .ok_or_else(|| AppError::PaymentInvalid("socio".into()))?;
                let person = renew(&mut tx, &row, membership).await?;
                let charge = NewCharge {
                    person,
                    payer: a.payer_person_id.unwrap_or(person),
                    description: &format!("Quota associativa {}", booked_on.year()),
                    section: None,
                    category: None,
                    nature: "membership_fee",
                };
                pay(&mut tx, &current, &row, &charge).await?
            };
            let origin = crate::recovery::origin(&headers, state.secure_cookies);
            out.receipt =
                Some(crate::receipts::issue(&mut tx, &current.tenant, payment, &origin).await?);
            out.payment_id = Some(payment);
        }
        "entry" | "expense" => {
            current.require(&mut tx, LEDGER_MANAGE).await?;
            let description = text(&a.description, "descrizione del movimento")?;
            let (column, source, created): (&str, &str, Uuid) = if a.kind == "entry" {
                let created = sqlx::query_scalar(
                    "insert into cash_entry (cash_account_id, entry_date, amount_cents, description, created_by_account_id)
                     values ($1, $2, $3, $4, $5) returning id",
                )
                .bind(account)
                .bind(booked_on)
                .bind(amount)
                .bind(&description)
                .bind(current.id)
                .fetch_one(&mut *tx)
                .await?;
                ("cash_entry_id", "cash_entry", created)
            } else {
                if amount >= 0 {
                    return Err(AppError::PaymentInvalid("una spesa è un'uscita".into()));
                }
                let created = sqlx::query_scalar(
                    "insert into expense (cash_account_id, organization_id, supplier, description, amount_cents,
                                          paid_on, created_by_account_id)
                     values ($1, $2, nullif(trim($3), ''), $4, $5, $6, $7) returning id",
                )
                .bind(account)
                .bind(a.organization_id)
                .bind(&a.supplier)
                .bind(&description)
                .bind(-amount)
                .bind(booked_on)
                .bind(current.id)
                .fetch_one(&mut *tx)
                .await?;
                ("expense_id", "expense", created)
            };
            if let Some(tag) = a.tag_id {
                sqlx::query("insert into tag_link (tag_id, source, source_id) values ($1, $2, $3)")
                    .bind(tag)
                    .bind(source)
                    .bind(created)
                    .execute(&mut *tx)
                    .await?;
            }
            link(&mut tx, id, column, created).await?;
        }
        "transfer" => {
            current.require(&mut tx, LEDGER_MANAGE).await?;
            let other = a
                .other_account_id
                .filter(|o| *o != account)
                .ok_or_else(|| AppError::PaymentInvalid("l'altro conto".into()))?;
            let same: bool = sqlx::query_scalar(
                "select exists (select 1 from cash_account where id = $1 and legal_entity_id = $2)",
            )
            .bind(other)
            .bind(entity)
            .fetch_one(&mut *tx)
            .await?;
            if !same {
                return Err(AppError::PaymentInvalid(
                    "un conto della stessa entità".into(),
                ));
            }
            // l'uscita va dalla banca all'altro conto, l'entrata dall'altro conto alla banca
            let (from, to) = if amount < 0 {
                (account, other)
            } else {
                (other, account)
            };
            let created: Uuid = sqlx::query_scalar(
                "insert into cash_transfer (from_cash_account_id, to_cash_account_id, amount_cents, transferred_on,
                                            note, created_by_account_id)
                 values ($1, $2, $3, $4, 'Da estratto conto', $5) returning id",
            )
            .bind(from)
            .bind(to)
            .bind(amount.abs())
            .bind(booked_on)
            .bind(current.id)
            .fetch_one(&mut *tx)
            .await?;
            link(&mut tx, id, "cash_transfer_id", created).await?;
        }
        _ => return Err(AppError::PaymentInvalid("tipo di assegnazione".into())),
    }
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(out)))
}

async fn link(
    conn: &mut PgConnection,
    id: Uuid,
    column: &str,
    target: Uuid,
) -> Result<(), AppError> {
    // `column` viene da questo file, mai dall'esterno
    sqlx::query(&format!(
        "update bank_transaction set {column} = $2, matched_at = now() where id = $1"
    ))
    .bind(id)
    .bind(target)
    .execute(conn)
    .await?;
    Ok(())
}

struct NewCharge<'a> {
    person: Uuid,
    payer: Uuid,
    description: &'a str,
    section: Option<Uuid>,
    category: Option<Uuid>,
    nature: &'a str,
}

/// La quota nuova, con una rata sola, pagata per intero dal bonifico sul suo conto.
async fn pay(
    conn: &mut PgConnection,
    current: &CurrentAccount,
    row: &Row,
    c: &NewCharge<'_>,
) -> Result<Uuid, AppError> {
    let charge: Uuid = sqlx::query_scalar(
        "insert into charge (legal_entity_id, person_id, section_id, source, description, fiscal_year,
                             list_amount_cents, revenue_category_id, revenue_nature_code, created_by_account_id)
         values ($1, $2, $3, 'manual', $4, $5, $6, $7, $8, $9) returning id",
    )
    .bind(row.entity)
    .bind(c.person)
    .bind(c.section)
    .bind(c.description)
    .bind(row.booked_on.year() as i16)
    .bind(row.amount)
    .bind(c.category)
    .bind(c.nature)
    .bind(current.id)
    .fetch_one(&mut *conn)
    .await
    .map_err(|_| AppError::NotFound)?;
    let installment: Uuid = sqlx::query_scalar(
        "insert into installment (charge_id, seq, due_date, amount_cents) values ($1, 1, $2, $3) returning id",
    )
    .bind(charge)
    .bind(row.booked_on)
    .bind(row.amount)
    .fetch_one(&mut *conn)
    .await?;
    let payment: Uuid = sqlx::query_scalar(
        "insert into payment (legal_entity_id, payer_person_id, method, amount_cents, status, received_on,
                              recorded_by_account_id, note, cash_account_id)
         values ($1, $2, 'bank_transfer', $3, 'succeeded', $4, $5, 'Da estratto conto', $6) returning id",
    )
    .bind(row.entity)
    .bind(c.payer)
    .bind(row.amount)
    .bind(row.booked_on)
    .bind(current.id)
    .bind(row.account)
    .fetch_one(&mut *conn)
    .await
    .map_err(|_| AppError::NotFound)?;
    sqlx::query("insert into payment_allocation (payment_id, installment_id, amount_cents) values ($1, $2, $3)")
        .bind(payment)
        .bind(installment)
        .bind(row.amount)
        .execute(&mut *conn)
        .await?;
    link(conn, row.id, "payment_id", payment).await?;
    Ok(payment)
}

/// Il periodo della tessera dal giorno del bonifico, se non è già coperto. Restituisce il socio.
async fn renew(conn: &mut PgConnection, row: &Row, membership: Uuid) -> Result<Uuid, AppError> {
    type Found = (
        Uuid,
        Uuid,
        String,
        i32,
        i32,
        Option<String>,
        Option<String>,
        bool,
    );
    let found: Option<Found> = sqlx::query_as(
        "select m.person_id, t.id, t.period_kind,
                (extract(year from t.duration) * 12 + extract(month from t.duration))::int,
                extract(day from t.duration)::int, t.fixed_start, t.rollover_day,
                exists (select 1 from membership_period p where p.membership_id = m.id
                          and $2 between p.starts_on and p.ends_on)
         from membership m join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
         where m.id = $1 and m.legal_entity_id = $3 and m.ended_on is null",
    )
    .bind(membership)
    .bind(row.booked_on)
    .bind(row.entity)
    .fetch_optional(&mut *conn)
    .await?;
    let (person, type_id, kind, months, days, fixed_start, rollover, covered) =
        found.ok_or(AppError::NotFound)?;
    if !covered {
        let (starts_on, ends_on) = membership::period_for(
            kind == "rolling",
            Duration { months, days },
            fixed_start.as_deref(),
            rollover.as_deref(),
            row.booked_on,
        )
        .ok_or(AppError::MembershipInvalid)?;
        sqlx::query(
            "insert into membership_period (membership_id, membership_type_id, starts_on, ends_on, source)
             values ($1, $2, $3, $4, 'payment')",
        )
        .bind(membership)
        .bind(type_id)
        .bind(starts_on)
        .bind(ends_on)
        .execute(&mut *conn)
        .await?;
        let today = crate::tenancy::today(&mut *conn).await?;
        membership::recompute(
            &mut *conn,
            Some(membership),
            today,
            "quota da estratto conto",
        )
        .await?;
    }
    Ok(person)
}

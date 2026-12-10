//! Righe dell'estratto conto assegnate a mano, quando non c'è una rata aperta da abbinare: ogni
//! riga diventa il movimento che è davvero.
//! - Un'entrata può diventare una quota nuova di una persona (un corso, la scuola di musica…) o la
//!   quota associativa di un socio, che ne rinnova il periodo dal giorno del bonifico. In entrambi
//!   i casi nasce l'incasso con la ricevuta.
//! - Un'uscita può diventare una spesa.
//! - Qualsiasi riga può diventare un movimento a mano (interessi, commissioni, contributi senza
//!   ricevuta) o un giroconto con un altro conto.

use crate::http::Valid;
use crate::sql::Fetch as _;
use axum::http::HeaderMap;
use chrono::{Datelike, NaiveDate};
use laravel::http::Created;
use laravel::prelude::{Authorizable as _, Inject, Params};
use serde::Serialize;
use uuid::Uuid;

use laravel::db::{self, col, values};
use laravel::model::create;

use crate::AppState;
use crate::actions::receipts::Receipt;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::membership::{self, Duration};
use crate::models::{self, LedgerPolicy, MembershipPolicy, PaymentPolicy};
use crate::support::time::{from_naive, to_naive};

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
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
#[utoipa::path(post, path = "/bank/transactions/{transaction}/assign", tag = "money", params(("transaction" = Uuid, Path)),
    request_body = AssignInput, security(("session" = [])),
    responses((status = 201, body = Assigned),
              (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn store(
    state: Inject<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Params(id): Params<Uuid>,
    Valid(a): Valid<AssignInput>,
) -> laravel::Result<Created<Assigned>> {
    let found = models::BankTransaction::query()
        .filter(models::BankTransaction::id.eq(id))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    if found.assigned() {
        return Err(AppError::PaymentInvalid("movimento già abbinato".into()).into());
    }
    let (entity, account, booked_on, amount) = (
        found.legal_entity_id,
        found.cash_account_id,
        to_naive(found.booked_on),
        found.amount_cents,
    );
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
            current.authorize(PaymentPolicy::record, ()).await?;
            if amount <= 0 {
                return Err(
                    AppError::PaymentInvalid("una quota si paga con un'entrata".into()).into(),
                );
            }
            let payment = if a.kind == "charge" {
                let person = a
                    .person_id
                    .ok_or_else(|| AppError::PaymentInvalid("persona".into()))?;
                let description = text(&a.description, "descrizione della quota")?;
                let (category, nature): (Option<Uuid>, String) = match &a.revenue_category {
                    Some(code) => db::table("revenue_category")
                        .select(["id", "revenue_nature_code"])
                        .filter(col("code").eq(code.as_str()))
                        .first::<(Uuid, String)>()
                        .await?
                        .map(|(id, nature)| (Some(id), nature))
                        .ok_or(AppError::NotFound)?,
                    None => (None, "specific_consideration".into()),
                };
                let charge = NewCharge {
                    person: Some(person),
                    organization: None,
                    payer: Some(a.payer_person_id.unwrap_or(person)),
                    payer_organization: None,
                    description: &description,
                    section: a.section_id,
                    category,
                    nature: &nature,
                };
                pay(&current, &row, &charge).await?
            } else {
                current.authorize(MembershipPolicy::admit, ()).await?;
                let membership = a
                    .membership_id
                    .ok_or_else(|| AppError::PaymentInvalid("socio".into()))?;
                let (person, organization) = renew(&row, membership).await?;
                // l'ente socio paga da sé, a meno che non paghi una persona per lui
                let payer = a.payer_person_id.or(person);
                let charge = NewCharge {
                    person,
                    organization,
                    payer,
                    payer_organization: organization.filter(|_| payer.is_none()),
                    description: &format!("Quota associativa {}", booked_on.year()),
                    section: None,
                    category: None,
                    nature: "membership_fee",
                };
                pay(&current, &row, &charge).await?
            };
            let origin = crate::tenancy::origin(&headers, state.secure_cookies);
            out.receipt =
                Some(crate::actions::receipts::issue(&current.tenant, payment, &origin).await?);
            out.payment_id = Some(payment);
        }
        "entry" | "expense" => {
            current.authorize(LedgerPolicy::manage, ()).await?;
            let description = text(&a.description, "descrizione del movimento")?;
            let (target, source, created) = if a.kind == "entry" {
                let created = create!(models::CashEntry {
                    cash_account_id: account,
                    entry_date: from_naive(booked_on),
                    amount_cents: amount,
                    description: &description,
                    created_by_account_id: current.id,
                })
                .await?
                .id;
                (Link::CashEntry(created), "cash_entry", created)
            } else {
                if amount >= 0 {
                    return Err(AppError::PaymentInvalid("una spesa è un'uscita".into()).into());
                }
                let created = create!(models::Expense {
                    cash_account_id: account,
                    organization_id: a.organization_id,
                    supplier: a
                        .supplier
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned),
                    description: &description,
                    amount_cents: -amount,
                    paid_on: from_naive(booked_on),
                    created_by_account_id: current.id,
                })
                .await?
                .id;
                (Link::Expense(created), "expense", created)
            };
            if let Some(tag) = a.tag_id {
                db::table("tag_link")
                    .insert(values! { tag_id: tag, source: source, source_id: created })
                    .await?;
            }
            link(id, target).await?;
        }
        "transfer" => {
            current.authorize(LedgerPolicy::manage, ()).await?;
            let other = a
                .other_account_id
                .filter(|o| *o != account)
                .ok_or_else(|| AppError::PaymentInvalid("l'altro conto".into()))?;
            let same = db::table("cash_account")
                .filter(col("id").eq(other) & col("legal_entity_id").eq(entity))
                .exists()
                .await?;
            if !same {
                return Err(AppError::PaymentInvalid("un conto della stessa entità".into()).into());
            }
            // l'uscita va dalla banca all'altro conto, l'entrata dall'altro conto alla banca
            let (from, to) = if amount < 0 {
                (account, other)
            } else {
                (other, account)
            };
            let created = create!(models::CashTransfer {
                from_cash_account_id: from,
                to_cash_account_id: to,
                amount_cents: amount.abs(),
                transferred_on: from_naive(booked_on),
                note: "Da estratto conto",
                created_by_account_id: current.id,
            })
            .await?
            .id;
            link(id, Link::CashTransfer(created)).await?;
        }
        _ => return Err(AppError::PaymentInvalid("tipo di assegnazione".into()).into()),
    }
    Ok(Created(out))
}

/// Il movimento che la riga dell'estratto conto diventa.
enum Link {
    Payment(Uuid),
    Expense(Uuid),
    CashEntry(Uuid),
    CashTransfer(Uuid),
}

async fn link(id: Uuid, target: Link) -> Result<(), AppError> {
    let row = models::BankTransaction::query().filter(models::BankTransaction::id.eq(id));
    let matched_at = laravel::now().timestamp();
    let update = row.update().matched_at(matched_at);
    match target {
        Link::Payment(p) => update.payment_id(p).await?,
        Link::Expense(e) => update.expense_id(e).await?,
        Link::CashEntry(e) => update.cash_entry_id(e).await?,
        Link::CashTransfer(t) => update.cash_transfer_id(t).await?,
    };
    Ok(())
}

struct NewCharge<'a> {
    person: Option<Uuid>,
    organization: Option<Uuid>,
    payer: Option<Uuid>,
    payer_organization: Option<Uuid>,
    description: &'a str,
    section: Option<Uuid>,
    category: Option<Uuid>,
    nature: &'a str,
}

/// La quota nuova, con una rata sola, pagata per intero dal bonifico sul suo conto.
async fn pay(current: &CurrentAccount, row: &Row, c: &NewCharge<'_>) -> Result<Uuid, AppError> {
    let charge = create!(models::Charge {
        legal_entity_id: row.entity,
        person_id: c.person,
        organization_id: c.organization,
        section_id: c.section,
        source: "manual",
        description: c.description,
        fiscal_year: row.booked_on.year() as i16,
        list_amount_cents: row.amount,
        revenue_category_id: c.category,
        revenue_nature_code: c.nature,
        created_by_account_id: current.id,
    })
    .await
    .map_err(|_| AppError::NotFound)?
    .id;
    let installment = create!(models::Installment {
        charge_id: charge,
        seq: 1_i16,
        due_date: from_naive(row.booked_on),
        amount_cents: row.amount,
    })
    .await?
    .id;
    let payment = create!(models::Payment {
        legal_entity_id: row.entity,
        payer_person_id: c.payer,
        payer_organization_id: c.payer_organization,
        method: "bank_transfer",
        amount_cents: row.amount,
        status: "succeeded",
        received_on: from_naive(row.booked_on),
        recorded_by_account_id: current.id,
        note: "Da estratto conto",
        cash_account_id: row.account,
    })
    .await
    .map_err(|_| AppError::NotFound)?
    .id;
    crate::actions::payments::allocate_to(payment, &[(installment, row.amount)]).await?;
    link(row.id, Link::Payment(payment)).await?;
    Ok(payment)
}

/// Il periodo della tessera dal giorno del bonifico, se non è già coperto. Restituisce il socio,
/// persona o ente.
async fn renew(row: &Row, membership: Uuid) -> Result<(Option<Uuid>, Option<Uuid>), AppError> {
    type Found = (
        Option<Uuid>,
        Option<Uuid>,
        Uuid,
        String,
        i32,
        i32,
        Option<String>,
        Option<String>,
        bool,
    );
    // SQL: durata del tipo di tessera, con i giorni a 0
    let found: Option<Found> = crate::sql::query(
        "select m.person_id, m.organization_id, t.id, t.period_kind,
                t.duration_months, 0, t.fixed_start, t.rollover_day,
                exists (select 1 from membership_period p where p.membership_id = m.id
                          and $2 between p.starts_on and p.ends_on)
         from membership m join membership_type t on t.tenant_id = m.tenant_id and t.id = m.membership_type_id
         where m.id = $1 and m.legal_entity_id = $3 and m.ended_on is null",
    )
    .bind(membership)
    .bind(row.booked_on)
    .bind(row.entity).optional()
    .await?;
    let (person, organization, type_id, kind, months, days, fixed_start, rollover, covered) =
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
        create!(models::MembershipPeriod {
            membership_id: membership,
            membership_type_id: type_id,
            starts_on: from_naive(starts_on),
            ends_on: from_naive(ends_on),
            source: "payment",
        })
        .await?;
        let today = crate::tenancy::today().await?;
        membership::recompute(Some(membership), today, "quota da estratto conto").await?;
    }
    Ok((person, organization))
}

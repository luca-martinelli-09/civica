//! Movimenti della prima nota corretti o tolti, di ogni origine: incassi (anche delle quote e delle
//! iscrizioni), commissioni, rimborsi, spese, movimenti a mano, giroconti. Niente blocchi: un
//! movimento abbinato a una riga della banca si scollega da solo, ricevute e fatture restano come
//! sono (si riemettono o si stornano a parte), e l'incasso che cambia importo o sparisce riapre le
//! rate e toglie l'anno di tessera che la quota aveva dato. Ogni scrittura finisce nel registro
//! delle modifiche (audit) con il prima e il dopo. Compensi e rimborsi spese restano di Collaboratori.

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::ledger::{classify, invalid, unclassify};
use crate::error::AppError;
use crate::support::time::to_naive;

/// Le origini che si correggono da qui.
pub const EDITABLE: &[&str] = &[
    "payment",
    "payment_fee",
    "refund",
    "expense",
    "cash_entry",
    "cash_transfer",
];

/// I metodi che un incasso può prendere a mano (il credito ha i suoi movimenti).
const PAYMENT_METHODS: &[&str] = &[
    "card",
    "paypal",
    "sepa_debit",
    "bank_transfer",
    "cash",
    "pos",
    "check",
    "voucher",
    "other",
];
const REFUND_METHODS: &[&str] = &["provider", "bank_transfer", "cash"];

/// Cosa tocca correggere o togliere un movimento: lo si mostra prima, e lo si restituisce dopo.
#[derive(Serialize, utoipa::ToSchema)]
pub struct MovementImpact {
    pub source: String,
    pub source_id: Uuid,
    /// Il giorno della riga della banca abbinata: si scollega se cambiano importo, data, conto o
    /// metodo, o se il movimento si toglie. Nella risposta di una modifica, la riga scollegata.
    pub bank_booked_on: Option<NaiveDate>,
    /// Ricevute e documenti fiscali dell'incasso (`2026/0012`): non cambiano.
    pub documents: Vec<String>,
    /// Addebiti pagati dall'incasso, che tornano da pagare se l'importo scende o l'incasso sparisce.
    pub charges: i64,
    /// L'incasso o il rimborso è in una chiusura di cassa, che resta come è stata contata.
    pub in_closing: bool,
}

/// Classificazione nuova di un movimento: sostituisce tag e centro di costo.
#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct Classification {
    pub cost_center_id: Option<Uuid>,
    #[serde(default)]
    pub tag_ids: Vec<Uuid>,
}

/// I campi da cambiare; quelli assenti (o null) restano come sono.
#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct MovementEdit {
    #[schema(value_type = Option<NaiveDate>)]
    pub day: Option<laravel::time::civil::Date>,
    /// Importo senza segno, in centesimi: il verso resta quello del movimento.
    pub amount_cents: Option<i64>,
    /// Il conto (incassi, spese, movimenti a mano).
    pub cash_account_id: Option<Uuid>,
    /// Il metodo (incassi e rimborsi).
    pub method: Option<String>,
    /// Chi paga (incassi) o il fornitore in anagrafica (spese).
    pub party_id: Option<Uuid>,
    /// Nota dell'incasso, motivo del rimborso, descrizione di spese e movimenti a mano.
    pub description: Option<String>,
    pub classification: Option<Classification>,
}

impl MovementEdit {
    /// Cambia qualcosa che la riga della banca ha riscontrato.
    fn touches_money(&self) -> bool {
        self.day.is_some()
            || self.amount_cents.is_some()
            || self.cash_account_id.is_some()
            || self.method.is_some()
    }
}

/// La colonna di `bank_transaction` che abbina il movimento, se ne ha una.
fn bank_column(source: &str) -> Option<&'static str> {
    match source {
        "payment" => Some("payment_id"),
        "expense" => Some("expense_id"),
        "cash_entry" => Some("cash_entry_id"),
        "cash_transfer" => Some("cash_transfer_id"),
        _ => None,
    }
}

fn check_source(source: &str) -> Result<(), AppError> {
    if EDITABLE.contains(&source) {
        Ok(())
    } else {
        Err(invalid(
            "compensi e rimborsi spese si correggono da Collaboratori",
        ))
    }
}

/// Cosa tocca il movimento, senza cambiarlo.
pub async fn impact(source: &str, id: Uuid) -> Result<MovementImpact, AppError> {
    check_source(source)?;
    let bank_booked_on = match bank_column(source) {
        Some(column) => {
            // SQL: colonna scelta fra le quattro di bank_transaction
            crate::sql::query_built(&format!(
                "select booked_on from bank_transaction where {column} = $1 limit 1"
            ))
            .bind(id)
            .scalar_optional()
            .await?
        }
        None => None,
    };
    let payment = matches!(source, "payment" | "payment_fee");
    let documents: Vec<String> = if payment {
        // SQL: numero leggibile dei documenti dell'incasso
        crate::sql::query(
            "select document_label(series, year, number) from fiscal_document
             where payment_id = $1 order by issued_on, number",
        )
        .bind(id)
        .scalar_all()
        .await?
    } else {
        Vec::new()
    };
    let charges: i64 = if source == "payment" {
        // SQL: addebiti distinti attraverso le rate ripartite
        crate::sql::query(
            "select count(distinct i.charge_id) from payment_allocation pa
             join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
             where pa.payment_id = $1",
        )
        .bind(id)
        .scalar_one()
        .await?
    } else {
        0
    };
    let in_closing = match source {
        "payment" | "payment_fee" => closed("payment", id).await?,
        "refund" => closed("refund", id).await?,
        _ => false,
    };
    Ok(MovementImpact {
        source: source.to_owned(),
        source_id: id,
        bank_booked_on,
        documents,
        charges,
        in_closing,
    })
}

async fn closed(table: &str, id: Uuid) -> Result<bool, AppError> {
    // SQL: tabella scelta fra payment e refund
    Ok(crate::sql::query_built(&format!(
        "select exists (select 1 from {table} where id = $1 and cash_closing_id is not null)"
    ))
    .bind(id)
    .scalar_one()
    .await?)
}

/// Scollega il movimento dalla riga della banca che lo abbina; il giorno di quella riga.
pub async fn unlink_bank(source: &str, id: Uuid) -> Result<Option<NaiveDate>, AppError> {
    let Some(column) = bank_column(source) else {
        return Ok(None);
    };
    // SQL: colonna scelta fra le quattro di bank_transaction
    let day: Option<NaiveDate> = crate::sql::query_built(&format!(
        "update bank_transaction set {column} = null, matched_at = null
         where {column} = $1 returning booked_on"
    ))
    .bind(id)
    .scalar_optional()
    .await?;
    Ok(day)
}

fn not_here(what: &str) -> AppError {
    invalid(format!("{what}: non si cambia su questo movimento"))
}

/// Corregge un movimento. Chi chiama controlla i permessi.
pub async fn edit(source: &str, id: Uuid, e: &MovementEdit) -> Result<MovementImpact, AppError> {
    let before = impact(source, id).await?;
    if e.amount_cents.is_some_and(|a| a <= 0) {
        return Err(invalid("importo"));
    }
    let description = e.description.as_deref().map(str::trim);
    let day = e.day.map(to_naive);
    match source {
        "payment" => edit_payment(id, e, day, description).await?,
        "payment_fee" => {
            if day.is_some() || e.cash_account_id.is_some() || e.method.is_some() {
                return Err(invalid(
                    "la commissione ha data, conto e metodo del suo incasso",
                ));
            }
            if e.party_id.is_some() || description.is_some() {
                return Err(not_here("controparte e descrizione"));
            }
            if let Some(fee) = e.amount_cents {
                // SQL: `update` condizionato allo stato, che conta le righe toccate
                update_found(
                    crate::sql::query(
                        "update payment set fee_cents = $2 where id = $1 and status = 'succeeded'",
                    )
                    .bind(id)
                    .bind(fee),
                )
                .await?;
            }
        }
        "refund" => edit_refund(id, e, day, description).await?,
        "expense" => {
            if e.method.is_some() {
                return Err(not_here("il metodo"));
            }
            if description == Some("") {
                return Err(invalid("descrizione"));
            }
            let party = match e.party_id {
                Some(p) => Some(crate::actions::parties::pair(Some(p)).await?),
                None => None,
            };
            // SQL: `coalesce` per cambiare solo i campi indicati, in una sola istruzione
            update_found(
                crate::sql::query(
                    "update expense set paid_on = coalesce($2, paid_on), amount_cents = coalesce($3, amount_cents),
                            cash_account_id = coalesce($4, cash_account_id), description = coalesce($5, description),
                            person_id = case when $6 then $7 else person_id end,
                            organization_id = case when $6 then $8 else organization_id end
                     where id = $1",
                )
                .bind(id)
                .bind(day)
                .bind(e.amount_cents)
                .bind(e.cash_account_id)
                .bind(description)
                .bind(party.is_some())
                .bind(party.as_ref().and_then(|p| p.person_id))
                .bind(party.as_ref().and_then(|p| p.organization_id)),
            )
            .await?;
        }
        "cash_entry" => {
            if e.method.is_some() || e.party_id.is_some() {
                return Err(not_here("metodo e controparte"));
            }
            if description == Some("") {
                return Err(invalid("descrizione"));
            }
            // SQL: `coalesce` per i soli campi indicati; il segno dell'importo resta quello della riga
            update_found(
                crate::sql::query(
                    "update cash_entry set entry_date = coalesce($2, entry_date),
                            amount_cents = coalesce(sign(amount_cents)::bigint * $3, amount_cents),
                            cash_account_id = coalesce($4, cash_account_id), description = coalesce($5, description)
                     where id = $1",
                )
                .bind(id)
                .bind(day)
                .bind(e.amount_cents)
                .bind(e.cash_account_id)
                .bind(description),
            )
            .await?;
        }
        "cash_transfer" => {
            if e.cash_account_id.is_some() {
                return Err(invalid(
                    "un giroconto ha due conti: toglilo e rifallo fra i conti giusti",
                ));
            }
            if e.method.is_some() || e.party_id.is_some() {
                return Err(not_here("metodo e controparte"));
            }
            // SQL: `coalesce` per i soli campi indicati, `nullif` per svuotare la nota
            update_found(
                crate::sql::query(
                    "update cash_transfer set transferred_on = coalesce($2, transferred_on),
                            amount_cents = coalesce($3, amount_cents),
                            note = case when $4::text is null then note else nullif($4, '') end
                     where id = $1",
                )
                .bind(id)
                .bind(day)
                .bind(e.amount_cents)
                .bind(description),
            )
            .await?;
        }
        _ => return Err(AppError::NotFound),
    }
    if let Some(c) = &e.classification {
        unclassify(source, id).await?;
        classify(source, id, c.cost_center_id, &c.tag_ids).await?;
    }
    let unlinked = if e.touches_money() {
        unlink_bank(source, id).await?
    } else {
        None
    };
    Ok(MovementImpact {
        bank_booked_on: unlinked,
        ..before
    })
}

async fn update_found(q: crate::sql::Query) -> Result<(), AppError> {
    if q.exec().await? == 0 {
        return Err(AppError::NotFound);
    }
    Ok(())
}

async fn edit_payment(
    id: Uuid,
    e: &MovementEdit,
    day: Option<NaiveDate>,
    note: Option<&str>,
) -> Result<(), AppError> {
    // SQL: lucchetto sull'incasso, con l'entità per controllare il conto
    let (entity, amount, refunded): (Uuid, i64, i64) = crate::sql::query(
        "select legal_entity_id, amount_cents,
                (select coalesce(sum(amount_cents), 0) from refund r where r.payment_id = p.id)::bigint
         from payment p where id = $1 and status = 'succeeded' and method <> 'credit' for update",
    )
    .bind(id)
    .optional()
    .await?
    .ok_or(AppError::NotFound)?;
    if let Some(m) = &e.method
        && !PAYMENT_METHODS.contains(&m.as_str())
    {
        return Err(invalid("metodo"));
    }
    if let Some(account) = e.cash_account_id {
        same_entity_account(account, entity).await?;
    }
    let party = match e.party_id {
        Some(p) => Some(crate::actions::parties::pair(Some(p)).await?),
        None => None,
    };
    let lowered = e.amount_cents.is_some_and(|new| new < amount);
    let charges = paid_charges(id).await?;
    if let Some(new) = e.amount_cents
        && new < amount
    {
        if refunded > new {
            return Err(invalid("l'incasso ha rimborsi più alti del nuovo importo"));
        }
        trim_allocations(id, new - refunded).await?;
    }
    // SQL: `coalesce` e `case` per i soli campi indicati, controparte compresa
    crate::sql::query(
        "update payment set received_on = coalesce($2, received_on), amount_cents = coalesce($3, amount_cents),
                method = coalesce($4, method), cash_account_id = coalesce($5, cash_account_id),
                note = case when $6::text is null then note else nullif($6, '') end,
                payer_person_id = case when $7 then $8 else payer_person_id end,
                payer_organization_id = case when $7 then $9 else payer_organization_id end
         where id = $1",
    )
    .bind(id)
    .bind(day)
    .bind(e.amount_cents)
    .bind(e.method.as_deref())
    .bind(e.cash_account_id)
    .bind(note)
    .bind(party.is_some())
    .bind(party.as_ref().and_then(|p| p.person_id))
    .bind(party.as_ref().and_then(|p| p.organization_id))
    .exec()
    .await?;
    if lowered {
        unpaid_effects(&charges).await?;
    }
    Ok(())
}

async fn same_entity_account(account: Uuid, entity: Uuid) -> Result<(), AppError> {
    // SQL: conto attivo della stessa entità
    let ok: bool = crate::sql::query(
        "select exists (select 1 from cash_account where id = $1 and active and legal_entity_id = $2)",
    )
    .bind(account)
    .bind(entity)
    .scalar_one()
    .await?;
    if ok {
        Ok(())
    } else {
        Err(invalid("il conto non è attivo o è di un'altra entità"))
    }
}

/// Riduce le ripartizioni dell'incasso fino a `room`, togliendo prima dalle rate che scadono dopo.
async fn trim_allocations(payment: Uuid, room: i64) -> Result<(), AppError> {
    // SQL: le ripartizioni con la scadenza della rata, dalla più lontana
    let rows: Vec<(Uuid, i64)> = crate::sql::query(
        "select pa.installment_id, pa.amount_cents from payment_allocation pa
         join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
         where pa.payment_id = $1 order by i.due_date desc, i.seq desc",
    )
    .bind(payment)
    .all()
    .await?;
    let mut excess = rows.iter().map(|r| r.1).sum::<i64>() - room;
    for (installment, cents) in rows {
        if excess <= 0 {
            break;
        }
        let cut = cents.min(excess);
        excess -= cut;
        let q = if cut == cents {
            // SQL: chiave composta della ripartizione, senza id proprio
            crate::sql::query(
                "delete from payment_allocation where payment_id = $1 and installment_id = $2",
            )
            .bind(payment)
            .bind(installment)
        } else {
            // SQL: decremento sul posto della ripartizione (chiave composta)
            crate::sql::query(
                "update payment_allocation set amount_cents = amount_cents - $3
                 where payment_id = $1 and installment_id = $2",
            )
            .bind(payment)
            .bind(installment)
            .bind(cut)
        };
        q.exec().await?;
    }
    Ok(())
}

async fn edit_refund(
    id: Uuid,
    e: &MovementEdit,
    day: Option<NaiveDate>,
    reason: Option<&str>,
) -> Result<(), AppError> {
    if e.cash_account_id.is_some() {
        return Err(invalid("il conto di un rimborso segue il suo metodo"));
    }
    if e.party_id.is_some() {
        return Err(not_here("la controparte (è quella dell'incasso)"));
    }
    if let Some(m) = &e.method
        && !REFUND_METHODS.contains(&m.as_str())
    {
        return Err(invalid("metodo"));
    }
    if reason == Some("") {
        return Err(invalid("motivo del rimborso"));
    }
    if let Some(new) = e.amount_cents {
        // SQL: quanto resta all'incasso senza questo rimborso, col lucchetto sull'incasso
        let room: i64 = crate::sql::query(
            "select p.amount_cents
                    - (select coalesce(sum(amount_cents), 0) from payment_allocation where payment_id = p.id)
                    - (select coalesce(sum(amount_cents), 0) from refund where payment_id = p.id and id <> r.id)
             from refund r join payment p on p.tenant_id = r.tenant_id and p.id = r.payment_id
             where r.id = $1 for update of p",
        )
        .bind(id)
        .scalar_optional()
        .await?
        .ok_or(AppError::NotFound)?;
        if new > room {
            return Err(invalid("il rimborso supera quanto resta dell'incasso"));
        }
    }
    // SQL: `coalesce` per i soli campi indicati; i rimborsi in credito non si toccano
    update_found(
        crate::sql::query(
            "update refund set refunded_on = coalesce($2, refunded_on), amount_cents = coalesce($3, amount_cents),
                    method = coalesce($4, method), reason = coalesce($5, reason)
             where id = $1 and method <> 'credit'",
        )
        .bind(id)
        .bind(day)
        .bind(e.amount_cents)
        .bind(e.method.as_deref())
        .bind(reason),
    )
    .await
}

/// Toglie un movimento. Un incasso non si cancella (ricevute e storia lo citano): passa ad
/// annullato senza nota di credito, e i suoi rimborsi spariscono con lui. Chi chiama controlla i
/// permessi.
pub async fn remove(source: &str, id: Uuid, by: Uuid) -> Result<MovementImpact, AppError> {
    let before = impact(source, id).await?;
    if source == "payment" {
        // il credito dato da questo incasso resterebbe da spendere senza i soldi che lo coprono
        // SQL: due `exists`
        let credited: bool = crate::sql::query(
            "select exists (select 1 from refund where payment_id = $1 and method = 'credit')
                 or exists (select 1 from prepaid_entry where payment_id = $1)",
        )
        .bind(id)
        .scalar_one()
        .await?;
        crate::actions::removals::refuse_if(credited, "payment.in_use")?;
    }
    let unlinked = unlink_bank(source, id).await?;
    match source {
        "payment" => {
            // SQL: annullamento condizionato allo stato, con l'ora del database
            update_found(
                crate::sql::query(
                    "update payment set status = 'cancelled', void_reason = 'eliminato dalla prima nota',
                            voided_at = (now() at time zone 'utc'), voided_by_account_id = $2
                     where id = $1 and status = 'succeeded' and method <> 'credit'",
                )
                .bind(id)
                .bind(by),
            )
            .await?;
            // SQL: i rimborsi dell'incasso, tranne quelli in credito
            crate::sql::query("delete from refund where payment_id = $1 and method <> 'credit'")
                .bind(id)
                .exec()
                .await?;
            unpaid_effects(&paid_charges(id).await?).await?;
        }
        "payment_fee" => {
            // SQL: `update` condizionato allo stato, che conta le righe toccate
            update_found(
                crate::sql::query(
                    "update payment set fee_cents = 0 where id = $1 and status = 'succeeded'",
                )
                .bind(id),
            )
            .await?;
        }
        "refund" => {
            // SQL: `delete` condizionato al metodo, che conta le righe toccate
            update_found(
                crate::sql::query("delete from refund where id = $1 and method <> 'credit'")
                    .bind(id),
            )
            .await?;
        }
        "expense" => {
            // il file sparisce con la pulizia notturna dei media senza riga
            // SQL: il proprietario polimorfico per nome, senza caricare le righe
            crate::sql::query("delete from media where model_type = $1 and model_id = $2")
                .bind(crate::actions::media::Collection::ExpenseAttachment.model_type())
                .bind(id)
                .exec()
                .await?;
            delete_row("expense", id).await?;
        }
        "cash_entry" => delete_row("cash_entry", id).await?,
        "cash_transfer" => delete_row("cash_transfer", id).await?,
        _ => return Err(AppError::NotFound),
    }
    if source != "payment" && source != "payment_fee" {
        unclassify(source, id).await?;
    }
    Ok(MovementImpact {
        bank_booked_on: unlinked,
        ..before
    })
}

/// Elimina per sempre un incasso registrato per errore: le rate tornano da pagare, la riga della
/// banca torna da abbinare, la quota non più pagata toglie l'anno di tessera. Ne resta traccia solo
/// nel registro delle modifiche. Rifiuta ciò che altri dati citano (ricevuta, rimborsi, credito,
/// chiusura di cassa) e gli incassi online: quelli si annullano o si rimborsano. Chi chiama
/// controlla i permessi.
pub async fn delete_payment(id: Uuid) -> Result<(), AppError> {
    let payment = crate::actions::payments::lock(id)
        .await?
        .ok_or(AppError::NotFound)?;
    crate::actions::removals::refuse_if(!payment.can_delete, "payment.in_use")?;

    let charges = paid_charges(id).await?;
    unlink_bank("payment", id).await?;
    unclassify("payment", id).await?;
    unclassify("payment_fee", id).await?;
    // SQL: chiave composta della ripartizione, senza id proprio
    crate::sql::query("delete from payment_allocation where payment_id = $1")
        .bind(id)
        .exec()
        .await?;
    delete_row("payment", id).await?;

    // un incasso già annullato non pagava più niente
    if payment.status == "succeeded" {
        unpaid_effects(&charges).await?;
    }
    Ok(())
}

async fn delete_row(table: &str, id: Uuid) -> Result<(), AppError> {
    // SQL: tabella scelta dal chiamante, mai dall'esterno
    update_found(crate::sql::query_built(&format!("delete from {table} where id = $1")).bind(id))
        .await
}

/// Gli addebiti che l'incasso paga, da guardare dopo che scende o sparisce.
pub(crate) async fn paid_charges(payment: Uuid) -> Result<Vec<Uuid>, AppError> {
    // SQL: addebiti distinti attraverso le rate ripartite
    Ok(crate::sql::query(
        "select distinct i.charge_id from payment_allocation pa
         join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
         where pa.payment_id = $1",
    )
    .bind(payment)
    .scalar_all()
    .await?)
}

/// Dopo che un incasso scende o sparisce: le quote non più pagate per intero tolgono l'anno di
/// tessera che avevano dato, e lo stato di quei soci si ricalcola. Le rate tornano aperte da sé
/// (`installment_status` conta solo gli incassi conclusi).
pub(crate) async fn unpaid_effects(charges: &[Uuid]) -> Result<(), AppError> {
    if charges.is_empty() {
        return Ok(());
    }
    // SQL: `delete … returning` sui periodi nati dal pagamento, col filtro condiviso delle quote pagate
    let members: Vec<Uuid> = crate::sql::query_built(&format!(
        "with gone as (
             delete from membership_period mp using charge c
             where mp.charge_id = c.id and mp.source = 'payment' and c.id = any($1) and not {}
             returning mp.membership_id
         )
         select distinct membership_id from gone",
        crate::booking_shares::PAID
    ))
    .bind(charges)
    .scalar_all()
    .await?;
    let today = crate::tenancy::today().await?;
    for member in members {
        crate::membership::recompute(Some(member), today, "incasso corretto o eliminato").await?;
    }
    Ok(())
}

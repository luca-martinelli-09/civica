//! Incassi registrati dalla segreteria (contanti, bonifico, POS, assegno) e ripartiti sulle rate,
//! dalla più vecchia (analisi M6, M7). Il vincolo differito del database impedisce di coprire una
//! rata o di ripartire un incasso oltre il suo importo; gli incassi online arrivano con i provider.

use crate::sql::Fetch as _;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use uuid::Uuid;

use laravel::db::{self, values};

use crate::error::AppError;

pub(crate) const MANUAL_METHODS: [&str; 8] = [
    "cash",
    "bank_transfer",
    "pos",
    "check",
    // un pagamento PayPal ricevuto fuori dal gestionale, registrato a mano
    "paypal",
    "credit",
    "voucher",
    "other",
];

/// Ripartisce un importo sulle rate in ordine, fino al residuo di ciascuna.
pub fn allocate(amount: i64, open: &[(Uuid, i64)]) -> Result<Vec<(Uuid, i64)>, String> {
    let mut left = amount;
    let mut out = vec![];
    for (id, due) in open {
        if left == 0 {
            break;
        }
        let part = left.min(*due);
        if part > 0 {
            out.push((*id, part));
            left -= part;
        }
    }
    if left > 0 {
        // shortcut: l'eccedenza diventerà credito (prepaid_account) con i ritiri e i rimborsi
        return Err("l'importo supera il residuo delle rate scelte".into());
    }
    Ok(out)
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PersonPayment {
    pub id: Uuid,
    pub method: String,
    pub amount_cents: i64,
    pub received_on: Option<NaiveDate>,
    pub status: String,
    pub payer_name: Option<String>,
    pub note: Option<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    pub receipt_id: Option<Uuid>,
    pub receipt_number: Option<String>,
    /// Parte non ripartita su rate né rimborsata: da rimborsare o mettere a credito.
    pub available_cents: i64,
    /// L'ultima nota di credito della ricevuta.
    pub credit_note_id: Option<Uuid>,
    pub credit_note_number: Option<String>,
    /// Quanto della ricevuta è già stornato dalle note di credito.
    pub reversed_cents: i64,
    /// Motivo dell'annullo, se annullato.
    pub void_reason: Option<String>,
    /// Commissione trattenuta dal provider (Stripe), registrata a parte.
    pub fee_cents: i64,
    /// Si può annullare: incasso manuale concluso, senza rimborsi e fuori da una chiusura di cassa.
    pub can_void: bool,
    /// Si può eliminare per sempre: manuale, senza ricevuta, rimborsi né chiusura di cassa, e non
    /// pagato col credito.
    pub can_delete: bool,
    /// Chi paga, persona o organizzazione.
    pub payer_party_id: Option<Uuid>,
    /// Con quale piattaforma si è incassato o si aspetta l'esito (`stripe`, `fake`); vuoto se manuale.
    pub provider: Option<String>,
    /// Come l'incasso è ripartito sulle rate.
    #[schema(value_type = Vec<Allocation>)]
    pub allocations: sqlx::types::Json<Vec<Allocation>>,
}

/// La parte di un incasso andata a una rata.
#[derive(Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct Allocation {
    pub installment_id: Uuid,
    pub amount_cents: i64,
}

/// Ripartisce l'incasso sulle rate: una riga per rata.
pub(crate) async fn allocate_to(payment: Uuid, parts: &[(Uuid, i64)]) -> laravel::Result<()> {
    let rows: Vec<_> = parts
        .iter()
        .map(|(installment, amount)| {
            values! { payment_id: payment, installment_id: *installment, amount_cents: *amount }
        })
        .collect();
    if !rows.is_empty() {
        db::table("payment_allocation").insert(rows).await?;
    }
    Ok(())
}

/// Incassi che riguardano un soggetto (persona o ente socio): dal back-office o dal portale.
pub(crate) async fn list(person: Uuid) -> Result<Vec<PersonPayment>, AppError> {
    // SQL: l'elenco comune con il filtro sul soggetto
    Ok(crate::sql::query_built(&format!(
        "{PAYMENTS}
         where p.payer_party_id = $1
            -- pagati dai tutori e liberati da un ritiro: senza più ripartizioni, si riconoscono
            -- dall'audit di quelle tolte dalle rate della persona (non dagli incassi dei fratelli)
            or (p.payer_person_id in (select guardian_id from guardianship where ward_id = $1)
                and not exists (select 1 from payment_allocation pa where pa.payment_id = p.id)
                and exists (select 1 from audit_log l
                            join installment i on i.id = (l.before ->> 'installment_id')::uuid
                            join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
                            where l.entity = 'payment_allocation' and l.action = 'delete'
                              and (l.before ->> 'payment_id')::uuid = p.id and c.party_id = $1))
            or exists (select 1 from payment_allocation pa
                       join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
                       join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
                       where pa.payment_id = p.id and c.party_id = $1)
         order by p.received_on desc nulls last, p.created_at desc"
    ))
    .bind(person)
    .all()
    .await?)
}

/// Incassi dell'addebito di una prenotazione: quelli ripartiti sulle sue rate e quelli che
/// l'annullo ha liberato, che restano da rimborsare o sono già rimborsati.
pub(crate) async fn of_charge(charge: Uuid) -> Result<Vec<PersonPayment>, AppError> {
    // SQL: l'elenco comune; le ripartizioni tolte con la rata annullata si leggono dall'audit
    // (`payment_allocation` non ricorda le righe cancellate)
    Ok(crate::sql::query_built(&format!(
        "{PAYMENTS}
         where p.id in (select pa.payment_id from payment_allocation pa
                        join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
                        where i.charge_id = $1
                        union
                        select (l.before ->> 'payment_id')::uuid from audit_log l
                        join installment i on i.id = (l.before ->> 'installment_id')::uuid
                        where l.entity = 'payment_allocation' and l.action = 'delete'
                          and i.charge_id = $1 and i.cancelled_at is not null)
         order by p.received_on desc nulls last, p.created_at desc"
    ))
    .bind(charge)
    .all()
    .await?)
}

/// Un incasso, bloccato fino alla fine della transazione.
pub(crate) async fn lock(id: Uuid) -> Result<Option<PersonPayment>, AppError> {
    // SQL: lucchetto a parte, l'elenco comune ha join esterni che `for update` non accetta
    crate::sql::query("select 1 from payment where id = $1 for update")
        .bind(id)
        .exec()
        .await?;
    Ok(
        crate::sql::query_built(&format!("{PAYMENTS} where p.id = $1"))
            .bind(id)
            .optional()
            .await?,
    )
}

/// Incassi ricevuti in un periodo, per le azioni della prima nota.
pub(crate) async fn in_period(
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<PersonPayment>, AppError> {
    // SQL: l'elenco comune con il filtro sul periodo
    Ok(crate::sql::query_built(&format!(
        "{PAYMENTS} where p.received_on between $1 and $2
         order by p.received_on desc nulls last, p.created_at desc"
    ))
    .bind(from)
    .bind(to)
    .all()
    .await?)
}

/// Ricevuta e ultima nota di credito (`lateral`), residuo e rimborsi per incasso; il filtro lo
/// aggiunge chi la usa.
const PAYMENTS: &str = "select p.id, p.method, p.amount_cents, p.received_on, p.status,
                coalesce(payer.first_name || ' ' || payer.last_name,
                         (select o.name from organization o where o.id = p.payer_organization_id)) as payer_name,
                p.note, p.created_at,
                d.id as receipt_id, document_label(d.series, d.year, d.number) as receipt_number,
                case when p.status = 'succeeded' then
                    p.amount_cents - coalesce((select sum(amount_cents) from payment_allocation where payment_id = p.id), 0)
                                   - coalesce((select sum(amount_cents) from refund where payment_id = p.id), 0)
                else 0 end::bigint as available_cents,
                n.id as credit_note_id, document_label(n.series, n.year, n.number) as credit_note_number,
                coalesce((select -sum(x.total_cents) from fiscal_document x
                          where x.related_document_id = d.id and x.kind = 'credit_note'), 0)::bigint as reversed_cents,
                p.void_reason, p.fee_cents::bigint as fee_cents,
                (p.status = 'succeeded' and p.provider is null and p.cash_closing_id is null
                 and not exists (select 1 from refund r where r.payment_id = p.id)) as can_void,
                (p.provider is null and p.cash_closing_id is null and p.method <> 'credit'
                 and not exists (select 1 from refund r where r.payment_id = p.id)
                 and not exists (select 1 from prepaid_entry e where e.payment_id = p.id)
                 and not exists (select 1 from fiscal_document f where f.payment_id = p.id)) as can_delete,
                p.payer_party_id,
                p.provider,
                coalesce((select jsonb_agg(jsonb_build_object('installment_id', pa.installment_id, 'amount_cents', pa.amount_cents))
                          from payment_allocation pa where pa.payment_id = p.id), '[]') as allocations
         from payment p left join person payer on payer.tenant_id = p.tenant_id and payer.id = p.payer_person_id
         left join fiscal_document d on d.tenant_id = p.tenant_id and d.payment_id = p.id and d.kind in ('receipt', 'donation_receipt') and not exists (select 1 from fiscal_document r where r.tenant_id = d.tenant_id and r.related_document_id = d.id and r.kind = 'receipt')
         left join lateral (select x.id, x.series, x.year, x.number from fiscal_document x
                            where x.related_document_id = d.id and x.kind = 'credit_note'
                            order by x.created_at desc limit 1) n on true";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ripartizione_dalla_piu_vecchia() {
        let (a, b, c) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let open = [(a, 5_000), (b, 5_000), (c, 5_000)];
        assert_eq!(allocate(7_000, &open).unwrap(), [(a, 5_000), (b, 2_000)]);
        assert_eq!(allocate(15_000, &open).unwrap().len(), 3);
        assert!(allocate(15_001, &open).is_err());
        // una rata già pagata (residuo zero) si salta
        assert_eq!(
            allocate(1_000, &[(a, 0), (b, 5_000)]).unwrap(),
            [(b, 1_000)]
        );
    }
}

//! Incassi registrati dalla segreteria (contanti, bonifico, POS, assegno) e ripartiti sulle rate,
//! dalla più vecchia (analisi M6, M7). Il vincolo differito del database impedisce di coprire una
//! rata o di ripartire un incasso oltre il suo importo; gli incassi online arrivano con i provider.

use crate::State;
use crate::sql::Fetch as _;
use axum::Json;
use axum::extract::Path;
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::db::{self, col, values};
use laravel::model::{create, update};

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::models::{self, PaymentPolicy};
use crate::support::time::from_naive;

pub(crate) const MANUAL_METHODS: [&str; 7] = [
    "cash",
    "bank_transfer",
    "pos",
    "check",
    "credit",
    "voucher",
    "other",
];

#[derive(Deserialize, utoipa::ToSchema)]
pub struct PaymentInput {
    /// Chi paga: serve sulla ricevuta per la detrazione. Assente solo per un voucher.
    #[serde(default)]
    pub payer_person_id: Option<Uuid>,
    /// Chi paga per un voucher (Comune, Regione, chi dà una borsa di studio).
    #[serde(default)]
    pub payer_organization_id: Option<Uuid>,
    /// `cash`, `bank_transfer`, `pos`, `check`, `credit`, `voucher` (quota pagata da terzi), `other`.
    pub method: String,
    pub amount_cents: i64,
    pub received_on: NaiveDate,
    #[serde(default)]
    pub note: Option<String>,
    /// Rate da coprire: l'importo va alle più vecchie per prime.
    pub installment_ids: Vec<Uuid>,
    /// Emette subito la ricevuta (predefinito).
    #[serde(default = "yes")]
    pub issue_receipt: bool,
}

fn yes() -> bool {
    true
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PaymentSaved {
    pub id: Uuid,
    /// Ricevuta emessa con l'incasso.
    pub receipt: Option<crate::receipts::Receipt>,
    /// Rate pagate per intero con questo incasso.
    pub settled: usize,
}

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

/// Registra un incasso manuale e lo ripartisce sulle rate scelte, dalla più vecchia.
/// Permesso `payment.record`.
#[utoipa::path(post, path = "/payments", tag = "money", request_body = PaymentInput,
    security(("session" = [])),
    responses((status = 201, body = PaymentSaved),
              (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)")))]
pub async fn record(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: axum::http::HeaderMap,
    Json(p): Json<PaymentInput>,
) -> Result<(StatusCode, Json<PaymentSaved>), AppError> {
    let invalid = |d: &str| AppError::PaymentInvalid(d.into());
    if !MANUAL_METHODS.contains(&p.method.as_str()) {
        return Err(invalid("metodo"));
    }
    if p.amount_cents <= 0 || p.installment_ids.is_empty() {
        return Err(invalid("importo e rate"));
    }
    // il voucher lo paga un'organizzazione; tutto il resto una persona
    let payer_ok = match p.method.as_str() {
        "voucher" => p.payer_organization_id.is_some() && p.payer_person_id.is_none(),
        _ => p.payer_person_id.is_some() && p.payer_organization_id.is_none(),
    };
    if !payer_ok {
        return Err(invalid(
            "chi paga: una persona, o un'organizzazione per un voucher",
        ));
    }
    current.authorize(PaymentPolicy::record, ()).await?;
    // la ricevuta prende questa data e il numero del suo anno: un 2062 scritto per errore aprirebbe
    // una serie nuova
    if p.received_on > crate::tenancy::today().await? {
        return Err(invalid("data dell'incasso nel futuro"));
    }
    // residuo di ogni rata, bloccata per l'incasso; prima le più vecchie
    // SQL: lucchetto sulle rate (`for update of i`) col residuo dagli incassi validi
    let open: Vec<(Uuid, i64, Uuid)> = crate::sql::query(
        "select i.id,
                i.amount_cents - coalesce((select sum(pa.amount_cents) from payment_allocation pa
                                           join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
                                           where pa.installment_id = i.id and p.status not in ('failed', 'cancelled')), 0)::bigint,
                c.legal_entity_id
         from installment i join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where i.id = any($1) and i.cancelled_at is null and c.cancelled_at is null
         order by i.due_date, c.created_at, i.seq
         for update of i",
    )
    .bind(&p.installment_ids).all()
    .await?;
    if open.len() != p.installment_ids.len() {
        return Err(invalid("rata annullata o sconosciuta"));
    }
    let entity = open[0].2;
    if open.iter().any(|(_, _, e)| *e != entity) {
        return Err(invalid("rate di entità diverse: un incasso per entità"));
    }
    let dues: Vec<(Uuid, i64)> = open.iter().map(|(id, due, _)| (*id, *due)).collect();
    let parts = allocate(p.amount_cents, &dues).map_err(AppError::PaymentInvalid)?;
    let id = create!(models::Payment {
        legal_entity_id: entity,
        payer_person_id: p.payer_person_id,
        method: &p.method,
        amount_cents: p.amount_cents,
        status: "succeeded",
        received_on: from_naive(p.received_on),
        recorded_by_account_id: current.id,
        note: p
            .note
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned),
        payer_organization_id: p.payer_organization_id,
    })
    .await
    .map_err(|e| {
        if crate::sql::is_foreign_key_violation(&e) {
            invalid("organizzazione sconosciuta")
        } else {
            e.into()
        }
    })?
    .id;
    if let (true, Some(payer)) = (p.method == "credit", p.payer_person_id) {
        // il credito non muove denaro: si scala dal conto del pagante, e niente nuova ricevuta
        current.authorize(PaymentPolicy::use_credit, ()).await?;
        let (account, balance) = crate::credit::account(payer, entity).await?;
        if balance < p.amount_cents {
            return Err(invalid("credito insufficiente"));
        }
        create!(models::PrepaidEntry {
            prepaid_account_id: account,
            amount_cents: -p.amount_cents,
            origin: "use",
            payment_id: id,
        })
        .await?;
    }
    allocate_to(id, &parts).await?;
    let settled = parts
        .iter()
        .filter(|(i, a)| dues.iter().any(|(d, due)| d == i && due == a))
        .count();
    // né il credito né il voucher sono denaro della famiglia: niente ricevuta
    let receipt = if p.issue_receipt && p.method != "credit" && p.method != "voucher" {
        let origin = crate::recovery::origin(&headers, state.secure_cookies);
        Some(crate::receipts::issue(&current.tenant, id, &origin).await?)
    } else {
        None
    };
    crate::booking_flow::confirm_paid(id).await?;
    crate::membership_fees::confirm_paid(id).await?;
    Ok((
        StatusCode::CREATED,
        Json(PaymentSaved {
            id,
            receipt,
            settled,
        }),
    ))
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
    /// Con quale piattaforma si è incassato o si aspetta l'esito (`stripe`, `fake`); vuoto se manuale.
    pub provider: Option<String>,
}

/// Incassi che riguardano la persona: pagati da lei o ripartiti sulle sue rate. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/payments", tag = "money", params(("person" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<PersonPayment>)))]
pub async fn of_person(
    current: CurrentAccount,
    Path(person): Path<Uuid>,
) -> Result<Json<Vec<PersonPayment>>, AppError> {
    current.authorize(PaymentPolicy::view_any, ()).await?;
    let rows = list(person).await?;
    Ok(Json(rows))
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

/// Incassi che riguardano una persona: dal back-office o dal portale.
pub(crate) async fn list(person: Uuid) -> Result<Vec<PersonPayment>, AppError> {
    // SQL: ricevuta e ultima nota di credito (`lateral`), residuo e rimborsi per incasso
    Ok(crate::sql::query(
        "select p.id, p.method, p.amount_cents, p.received_on, p.status,
                coalesce(payer.first_name || ' ' || payer.last_name,
                         (select o.name from organization o where o.id = p.payer_organization_id)) as payer_name,
                p.note, p.created_at,
                d.id as receipt_id, d.year || '/' || lpad(d.number::text, 4, '0') as receipt_number,
                case when p.status = 'succeeded' then
                    p.amount_cents - coalesce((select sum(amount_cents) from payment_allocation where payment_id = p.id), 0)
                                   - coalesce((select sum(amount_cents) from refund where payment_id = p.id), 0)
                else 0 end::bigint as available_cents,
                n.id as credit_note_id, n.year || '/' || lpad(n.number::text, 4, '0') as credit_note_number,
                coalesce((select -sum(x.total_cents) from fiscal_document x
                          where x.related_document_id = d.id and x.kind = 'credit_note'), 0)::bigint as reversed_cents,
                p.void_reason, p.fee_cents::bigint as fee_cents,
                (p.status = 'succeeded' and p.provider is null and p.cash_closing_id is null
                 and not exists (select 1 from refund r where r.payment_id = p.id)) as can_void,
                p.provider
         from payment p left join person payer on payer.tenant_id = p.tenant_id and payer.id = p.payer_person_id
         left join fiscal_document d on d.tenant_id = p.tenant_id and d.payment_id = p.id and d.kind in ('receipt', 'donation_receipt') and not exists (select 1 from fiscal_document r where r.tenant_id = d.tenant_id and r.related_document_id = d.id and r.kind = 'receipt')
         left join lateral (select x.id, x.year, x.number from fiscal_document x
                            where x.related_document_id = d.id and x.kind = 'credit_note'
                            order by x.created_at desc limit 1) n on true
         where p.payer_person_id = $1
            -- pagati dai tutori: un incasso liberato da un ritiro non ha più ripartizioni sulla persona
            or p.payer_person_id in (select guardian_id from guardianship where ward_id = $1)
            or exists (select 1 from payment_allocation pa
                       join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
                       join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
                       where pa.payment_id = p.id and c.person_id = $1)
         order by p.received_on desc nulls last, p.created_at desc",
    )
    .bind(person).all()
    .await?)
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct VoidInput {
    pub reason: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Voided {
    /// Nota di credito che storna la ricevuta dell'incasso annullato.
    pub credit_note: Option<crate::fiscal::CreditNote>,
    /// Avviso: annulla chi ha registrato l'incasso (separazione dei compiti).
    pub warning: Option<String>,
}

/// Annulla un incasso manuale registrato per errore: non si cancella, passa ad annullato con motivo
/// e autore. Le rate tornano da pagare, la ricevuta si storna con una nota di credito, un pagamento
/// col credito torna sul conto, un bonifico dell'estratto conto torna da abbinare. Permesso
/// `payment.void`.
#[utoipa::path(post, path = "/payments/{payment}/void", tag = "money", params(("payment" = Uuid, Path)),
    request_body = VoidInput, security(("session" = [])),
    responses((status = 200, body = Voided), (status = 400, body = ErrorBody, description = "`payment.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody, description = "incasso sconosciuto o non concluso")))]
pub async fn void(
    State(state): State<AppState>,
    current: CurrentAccount,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(v): Json<VoidInput>,
) -> Result<Json<Voided>, AppError> {
    let invalid = |d: &str| AppError::PaymentInvalid(d.into());
    let reason = v.reason.trim();
    if reason.is_empty() {
        return Err(invalid("motivo dell'annullo"));
    }
    current.authorize(PaymentPolicy::void, ()).await?;
    // SQL: lucchetto sull'incasso insieme al rimborsato, in una sola lettura
    let (entity, payer, method, amount, provider, closing, recorded_by, refunded): VoidRow =
        crate::sql::query(
            "select legal_entity_id, payer_person_id, method, amount_cents, provider, cash_closing_id,
                    recorded_by_account_id,
                    (select coalesce(sum(amount_cents), 0) from refund r where r.payment_id = p.id)::bigint
             from payment p where id = $1 and status = 'succeeded' for update",
        )
        .bind(id).optional()
        .await?
        .ok_or(AppError::NotFound)?;
    if provider.is_some() {
        return Err(invalid("pagamento online: si rimborsa tramite il provider"));
    }
    if closing.is_some() {
        return Err(invalid("l'incasso è già in una chiusura di cassa"));
    }
    if refunded > 0 {
        return Err(invalid("l'incasso ha già dei rimborsi"));
    }
    // le ripartizioni di un incasso annullato non contano più: le rate tornano da pagare
    update!(models::Payment::query().filter(models::Payment::id.eq(id)) {
        status: "cancelled",
        void_reason: reason,
        voided_at: laravel::now().timestamp(),
        voided_by_account_id: current.id,
    })
    .await?;
    db::table("bank_transaction")
        .filter(col("payment_id").eq(id))
        .update(values! { payment_id: None::<Uuid>, matched_at: None::<laravel::time::Timestamp> })
        .await?;
    if method == "credit"
        && let Some(payer) = payer
    {
        let (account, _) = crate::credit::account(payer, entity).await?;
        create!(models::PrepaidEntry {
            prepaid_account_id: account,
            amount_cents: amount,
            origin: "manual",
            payment_id: id,
            note: format!("Annullo: {reason}"),
        })
        .await?;
    }
    let credit_note = match crate::credit::receipt_left(id).await? {
        Some((receipt, left)) if left > 0 => {
            let origin = crate::recovery::origin(&headers, state.secure_cookies);
            Some(
                crate::fiscal::issue_credit_note(
                    &origin,
                    receipt,
                    Some(left),
                    &format!("Annullo dell'incasso: {reason}"),
                )
                .await?,
            )
        }
        _ => None,
    };
    // shortcut: la separazione dei compiti è un avviso; il blocco arriva coi controlli sulle operazioni
    let warning = (recorded_by == Some(current.id)).then(|| {
        "annulla chi ha registrato l'incasso: meglio che lo faccia un'altra persona".into()
    });
    Ok(Json(Voided {
        credit_note,
        warning,
    }))
}

/// Entità, pagante, metodo, importo, provider, chiusura di cassa, chi l'ha registrato, rimborsato.
type VoidRow = (
    Uuid,
    Option<Uuid>,
    String,
    i64,
    Option<String>,
    Option<Uuid>,
    Option<Uuid>,
    i64,
);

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

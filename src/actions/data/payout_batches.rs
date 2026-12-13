//! Le query di `http::handlers::payout_batches`.

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Una riga da pagare: id, nome, importo, conto valido del beneficiario e se è verificato.
pub type Payable = (Uuid, String, i64, Option<Uuid>, bool);

/// Un bonifico della distinta: riga, intestatario, IBAN cifrato, causale, importo.
pub type Transfer = (Uuid, String, Vec<u8>, String, i64);

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PayoutBatch {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub execution_date: NaiveDate,
    pub status: String,
    pub transfers: i64,
    pub total_cents: i64,
}

/// I compensi non pagati dell'entità, bloccati: una distinta alla volta.
pub async fn lock_compensations(legal_entity: Uuid) -> laravel::Result<Vec<Payable>> {
    // SQL: `for update of c` con il conto valido in `left join`
    crate::sql::query(
        "select c.id, p.first_name || ' ' || p.last_name, c.amount_cents, a.id, a.verified_at is not null
         from compensation c
         join engagement g on g.tenant_id = c.tenant_id and g.id = c.engagement_id
         join section u on u.tenant_id = g.tenant_id and u.id = g.section_id
         join person p on p.tenant_id = g.tenant_id and p.id = g.person_id
         left join payee_bank_account a on a.tenant_id = g.tenant_id and a.person_id = g.person_id and a.valid_to is null
         where u.legal_entity_id = $1 and c.payout_batch_id is null and c.amount_cents > 0
         order by p.last_name, p.first_name
         for update of c",
    )
    .bind(legal_entity).all()
    .await
}

/// I rimborsi spese approvati e non pagati dell'entità, bloccati.
pub async fn lock_claims(legal_entity: Uuid) -> laravel::Result<Vec<Payable>> {
    // SQL: `for update of c` con il conto valido in `left join`
    crate::sql::query(
        "select c.id, p.first_name || ' ' || p.last_name || ' (rimborso)', c.amount_cents, a.id, a.verified_at is not null
         from expense_claim c
         join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
         left join payee_bank_account a on a.tenant_id = c.tenant_id and a.person_id = c.person_id and a.valid_to is null
         where c.legal_entity_id = $1 and c.status = 'approved' and c.payout_batch_id is null
         order by p.last_name, p.first_name
         for update of c",
    )
    .bind(legal_entity).all()
    .await
}

/// Le distinte, dalla più recente, con numero e totale dei bonifici.
pub async fn list() -> laravel::Result<Vec<PayoutBatch>> {
    // SQL: conteggi e somme di due tabelle per distinta, e il contratto in chrono
    crate::sql::query(
        "select b.id, b.legal_entity_id, b.execution_date, b.status,
                (select count(*) from compensation c where c.payout_batch_id = b.id)
                  + (select count(*) from expense_claim c where c.payout_batch_id = b.id) as transfers,
                (select coalesce(sum(c.amount_cents), 0)::bigint from compensation c where c.payout_batch_id = b.id)
                  + (select coalesce(sum(c.amount_cents), 0)::bigint from expense_claim c where c.payout_batch_id = b.id) as total_cents
         from payout_batch b order by b.created_at desc",
    ).all()
    .await
}

/// I bonifici della distinta, compensi e rimborsi, per causale.
pub async fn transfers(batch: Uuid) -> laravel::Result<Vec<Transfer>> {
    // SQL: `union all` di compensi e rimborsi con le causali composte
    crate::sql::query(
        "select c.id, a.holder_name, a.iban_enc,
                'Compenso ' || p.first_name || ' ' || p.last_name || ' dal ' || to_char(c.period_start, 'DD/MM/YYYY')
                  || ' al ' || to_char(c.period_end, 'DD/MM/YYYY'), c.amount_cents
         from compensation c join payee_bank_account a on a.tenant_id = c.tenant_id and a.id = c.paid_to_account_id
         join engagement g on g.tenant_id = c.tenant_id and g.id = c.engagement_id
         join person p on p.tenant_id = g.tenant_id and p.id = g.person_id
         where c.payout_batch_id = $1
         union all
         select c.id, a.holder_name, a.iban_enc, 'Rimborso spese ' || p.first_name || ' ' || p.last_name || ': ' || c.description,
                c.amount_cents
         from expense_claim c join payee_bank_account a on a.tenant_id = c.tenant_id and a.id = c.paid_to_account_id
         join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
         where c.payout_batch_id = $1
         order by 4",
    )
    .bind(batch).all()
    .await
}

//! Le query di `http::handlers::section_revenue`.

use chrono::NaiveDate;
use laravel::db::{self, col};
use laravel::time::civil::Date;
use serde_json::Value;
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Ricevute, note di credito, rimborsato, passato a credito, senza ricevuta, liberato.
pub type Check = (i64, i64, i64, i64, i64, i64);

/// Le rate non annullate che scadono nel periodo: importo, sezione dell'addebito e divisione.
pub async fn expected(
    legal_entity_id: Uuid,
    from: Date,
    to: Date,
) -> laravel::Result<Vec<(i64, Option<String>, Option<Value>)>> {
    db::table("installment as i")
        .join(
            "charge as c",
            col("c.tenant_id").eq(col("i.tenant_id")) & col("c.id").eq(col("i.charge_id")),
        )
        .left_join(
            "section as s",
            col("s.tenant_id").eq(col("c.tenant_id")) & col("s.id").eq(col("c.section_id")),
        )
        .select(["i.amount_cents", "s.code", "c.section_split"])
        .filter(col("c.legal_entity_id").eq(legal_entity_id))
        .filter(col("i.cancelled_at").is_null() & col("c.cancelled_at").is_null())
        .filter(col("i.due_date").between(from, to))
        .get()
        .await
}

/// Le somme di quadratura degli incassi ricevuti nel periodo.
pub async fn check(
    legal_entity_id: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> laravel::Result<Check> {
    // la quadratura si fa sugli stessi incassi: quelli ricevuti nel periodo
    // SQL: CTE degli incassi del periodo e sei somme di quadratura in una sola lettura
    crate::sql::query(
            "with p as (select id from payment where legal_entity_id = $1 and status = 'succeeded'
                                                 and received_on between $2 and $3),
                  r as (select d.id, d.total_cents from fiscal_document d join p on p.id = d.payment_id
                        where d.kind in ('receipt', 'donation_receipt'))
             select coalesce((select sum(total_cents) from r), 0)::bigint,
                    coalesce((select sum(n.total_cents) from fiscal_document n join r on r.id = n.related_document_id
                              where n.kind = 'credit_note'), 0)::bigint,
                    coalesce((select sum(f.amount_cents) from refund f join p on p.id = f.payment_id
                              where f.method <> 'credit'), 0)::bigint,
                    coalesce((select sum(f.amount_cents) from refund f join p on p.id = f.payment_id
                              where f.method = 'credit'), 0)::bigint,
                    coalesce((select sum(a.amount_cents) from payment_allocation a join p on p.id = a.payment_id
                              where not exists (select 1 from fiscal_document d where d.payment_id = a.payment_id
                                                  and d.kind in ('receipt', 'donation_receipt'))), 0)::bigint,
                    coalesce((select sum(x.amount_cents
                                         - coalesce((select sum(a.amount_cents) from payment_allocation a
                                                     where a.payment_id = x.id), 0)
                                         - coalesce((select sum(f.amount_cents) from refund f
                                                     where f.payment_id = x.id), 0))
                              from payment x join p on p.id = x.id
                              where exists (select 1 from fiscal_document d where d.payment_id = x.id
                                              and d.kind in ('receipt', 'donation_receipt'))), 0)::bigint",
        )
        .bind(legal_entity_id)
        .bind(from)
        .bind(to)
        .one()
        .await
}

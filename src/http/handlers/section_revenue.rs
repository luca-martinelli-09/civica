//! Incassi per sezione di un periodo, anche come file, e la quadratura con atteso, ricevute,
//! storni e rimborsi. Il calcolo per sezione è in `actions::section_revenue`.

use crate::http::Query;
use crate::sql::Fetch as _;
use laravel::http::Json;
use laravel::prelude::{Authorizable as _, Inject};
use std::collections::BTreeMap;

use axum::response::Response;
use chrono::NaiveDate;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use laravel::db::{self, col};

use crate::AppState;
use crate::actions::section_revenue::{SectionRevenue, by_split, revenue_table, rows};
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::PaymentPolicy;
use crate::support::time::to_naive;
use crate::tabular::FileFormat;

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct RevenueQuery {
    pub legal_entity_id: Uuid,
    /// Incassi ricevuti da questo giorno…
    #[param(value_type = NaiveDate)]
    pub from: laravel::time::civil::Date,
    /// …a questo, compreso.
    #[param(value_type = NaiveDate)]
    pub to: laravel::time::civil::Date,
    /// `csv` (predefinito), `xlsx` o `pdf`; solo per l'esportazione.
    #[param(inline, nullable)]
    pub format: Option<FileFormat>,
}

async fn compute(
    current: &CurrentAccount,
    legal_entity_id: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<SectionRevenue>, AppError> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let out = rows(&current.tenant.default_locale, legal_entity_id, from, to).await?;
    Ok(out)
}

/// Incassi di un periodo divisi per sezione. Permesso `payment.record`.
#[utoipa::path(get, path = "/revenue/by-section", tag = "money", params(RevenueQuery),
    security(("session" = [])), responses((status = 200, body = Vec<SectionRevenue>)))]
pub async fn index(
    current: CurrentAccount,
    Query(q): Query<RevenueQuery>,
) -> laravel::Result<Json<Vec<SectionRevenue>>> {
    let rows = compute(
        &current,
        q.legal_entity_id,
        to_naive(q.from),
        to_naive(q.to),
    )
    .await?;
    Ok(Json(rows))
}

/// Gli stessi incassi per sezione come file. Permesso `payment.record`.
#[utoipa::path(get, path = "/revenue/by-section/export", tag = "money", params(RevenueQuery),
    security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream")))]
pub async fn export(
    state: Inject<AppState>,
    current: CurrentAccount,
    Query(q): Query<RevenueQuery>,
) -> Result<Response, AppError> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let table = revenue_table(
        &current.tenant.default_locale,
        q.legal_entity_id,
        to_naive(q.from),
        to_naive(q.to),
    )
    .await?;
    table
        .download(
            q.format.unwrap_or(FileFormat::Csv),
            state.pdf_service.as_deref(),
            &format!("Incassi per sezione dal {} al {}", q.from, q.to),
        )
        .await
}

#[laravel::query]
#[derive(utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
pub struct OverviewQuery {
    pub legal_entity_id: Uuid,
    #[param(value_type = NaiveDate)]
    pub from: laravel::time::civil::Date,
    #[param(value_type = NaiveDate)]
    pub to: laravel::time::civil::Date,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SectionBalance {
    pub section: Option<String>,
    pub name: String,
    /// Rate (non annullate) che scadono nel periodo.
    pub expected_cents: i64,
    /// Incassato nel periodo (anche su rate di altri periodi).
    pub collected_cents: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RevenueOverview {
    pub sections: Vec<SectionBalance>,
    pub expected_cents: i64,
    pub collected_cents: i64,
    /// Ricevute (anche per erogazioni liberali) degli incassi del periodo.
    pub receipts_cents: i64,
    /// Note di credito su quelle ricevute, negative: storni fiscali, solo informazione.
    pub credit_notes_cents: i64,
    /// Denaro restituito su quegli incassi (contanti, bonifico, provider).
    pub refunded_cents: i64,
    /// Parti di quegli incassi passate a credito della persona.
    pub to_credit_cents: i64,
    /// Incassato senza ricevuta: voucher pagati da terzi e pagamenti col credito.
    pub unreceipted_cents: i64,
    /// Parti di incassi con ricevuta liberate (trasferimenti, scelte tolte) e non ancora
    /// rimborsate né passate a credito.
    pub free_cents: i64,
}

/// Atteso e incassato per sezione, con le ricevute del periodo per la quadratura.
/// Permesso `payment.record`.
#[utoipa::path(get, path = "/revenue/overview", tag = "money", params(OverviewQuery),
    security(("session" = [])), responses((status = 200, body = RevenueOverview)))]
pub async fn overview(
    current: CurrentAccount,
    Query(q): Query<OverviewQuery>,
) -> laravel::Result<Json<RevenueOverview>> {
    let collected = compute(
        &current,
        q.legal_entity_id,
        to_naive(q.from),
        to_naive(q.to),
    )
    .await?;
    current.authorize(PaymentPolicy::record, ()).await?;
    let expected_rows: Vec<(i64, Option<String>, Option<Value>)> = db::table("installment as i")
        .join(
            "charge as c",
            col("c.tenant_id").eq(col("i.tenant_id")) & col("c.id").eq(col("i.charge_id")),
        )
        .left_join(
            "section as s",
            col("s.tenant_id").eq(col("c.tenant_id")) & col("s.id").eq(col("c.section_id")),
        )
        .select(["i.amount_cents", "s.code", "c.section_split"])
        .filter(col("c.legal_entity_id").eq(q.legal_entity_id))
        .filter(col("i.cancelled_at").is_null() & col("c.cancelled_at").is_null())
        .filter(col("i.due_date").between(q.from, q.to))
        .get()
        .await?;
    // la quadratura si fa sugli stessi incassi: quelli ricevuti nel periodo
    type Check = (i64, i64, i64, i64, i64, i64);
    // SQL: CTE degli incassi del periodo e sei somme di quadratura in una sola lettura
    let (receipts_cents, credit_notes_cents, refunded_cents, to_credit_cents, unreceipted_cents, free_cents): Check =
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
        .bind(q.legal_entity_id)
        .bind(to_naive(q.from))
        .bind(to_naive(q.to)).one()
        .await?;
    let expected = by_split(expected_rows);
    let mut sections: BTreeMap<Option<String>, (String, i64, i64)> = BTreeMap::new();
    for r in collected {
        sections.insert(r.section, (r.name, 0, r.amount_cents));
    }
    for (section, amount) in expected {
        sections
            .entry(section.clone())
            .or_insert_with(|| (String::new(), 0, 0))
            .1 += amount;
    }
    let sections: Vec<SectionBalance> = sections
        .into_iter()
        .map(
            |(section, (name, expected_cents, collected_cents))| SectionBalance {
                name: if name.is_empty() {
                    section.clone().unwrap_or_else(|| "Ente".into())
                } else {
                    name
                },
                section,
                expected_cents,
                collected_cents,
            },
        )
        .collect();
    Ok(Json(RevenueOverview {
        expected_cents: sections.iter().map(|s| s.expected_cents).sum(),
        collected_cents: sections.iter().map(|s| s.collected_cents).sum(),
        sections,
        receipts_cents,
        credit_notes_cents,
        refunded_cents,
        to_credit_cents,
        unreceipted_cents,
        free_cents,
    }))
}

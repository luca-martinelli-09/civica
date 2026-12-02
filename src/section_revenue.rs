//! Incassi per sezione (analisi M5, pacchetto multi-sport): ogni importo incassato su una rata va
//! alla sezione del suo addebito, o si divide secondo la ripartizione che l'addebito ha preso dal
//! listino. I centesimi non si perdono: il resto della divisione va alla quota più grande.

use crate::sql::Fetch as _;
use std::collections::BTreeMap;

use crate::State;
use axum::Json;
use axum::extract::Query;
use axum::response::Response;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use laravel::auth::Authorizable as _;
use laravel::db::{self, col};

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::AppError;
use crate::models::{self, PaymentPolicy};
use crate::support::time::from_naive;
use crate::tabular::{Cell, FileFormat, Table};

#[derive(Deserialize, utoipa::IntoParams)]
pub struct RevenueQuery {
    pub legal_entity_id: Uuid,
    /// Incassi ricevuti da questo giorno…
    pub from: NaiveDate,
    /// …a questo, compreso.
    pub to: NaiveDate,
    /// `csv` (predefinito), `xlsx` o `pdf`; solo per l'esportazione.
    #[param(inline)]
    pub format: Option<FileFormat>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SectionRevenue {
    /// Codice della sezione; assente = l'ente, senza sezione.
    pub section: Option<String>,
    pub name: String,
    pub amount_cents: i64,
}

/// Divide un importo in quote (punti base): il resto va alla quota più grande.
fn divide(amount: i64, shares: &[(Option<String>, i64)]) -> Vec<(Option<String>, i64)> {
    let mut parts: Vec<(Option<String>, i64)> = shares
        .iter()
        .map(|(s, bp)| (s.clone(), amount * bp / 10_000))
        .collect();
    let rest = amount - parts.iter().map(|p| p.1).sum::<i64>();
    if let Some(biggest) = shares
        .iter()
        .enumerate()
        .max_by_key(|(_, s)| s.1)
        .map(|(i, _)| i)
    {
        parts[biggest].1 += rest;
    }
    parts
}

/// Importi (con sezione e ripartizione dell'addebito) sommati per sezione.
fn by_split(rows: Vec<(i64, Option<String>, Option<Value>)>) -> BTreeMap<Option<String>, i64> {
    let mut totals: BTreeMap<Option<String>, i64> = BTreeMap::new();
    for (amount, section, split) in rows {
        let shares: Vec<(Option<String>, i64)> = split
            .as_ref()
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .map(|s| {
                        (
                            s["section"].as_str().map(str::to_owned),
                            s["share_bp"].as_i64().unwrap_or(0),
                        )
                    })
                    .collect()
            })
            .unwrap_or_else(|| vec![(section, 10_000)]);
        for (s, part) in divide(amount, &shares) {
            *totals.entry(s).or_default() += part;
        }
    }
    totals
}

async fn compute(
    _state: &AppState,
    current: &CurrentAccount,
    q: &RevenueQuery,
) -> Result<Vec<SectionRevenue>, AppError> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let out = rows(
        &current.tenant.default_locale,
        q.legal_entity_id,
        q.from,
        q.to,
    )
    .await?;
    Ok(out)
}

/// Incassi del periodo sommati per sezione, senza permessi né transazione.
async fn rows(
    locale: &str,
    legal_entity_id: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<SectionRevenue>, AppError> {
    let rows: Vec<(i64, Option<String>, Option<Value>)> = db::table("payment_allocation as a")
        .join(
            "payment as p",
            col("p.tenant_id").eq(col("a.tenant_id")) & col("p.id").eq(col("a.payment_id")),
        )
        .join(
            "installment as i",
            col("i.tenant_id").eq(col("a.tenant_id")) & col("i.id").eq(col("a.installment_id")),
        )
        .join(
            "charge as c",
            col("c.tenant_id").eq(col("i.tenant_id")) & col("c.id").eq(col("i.charge_id")),
        )
        .left_join(
            "section as s",
            col("s.tenant_id").eq(col("c.tenant_id")) & col("s.id").eq(col("c.section_id")),
        )
        .select(["a.amount_cents", "s.code", "c.section_split"])
        .filter(col("p.legal_entity_id").eq(legal_entity_id) & col("p.status").eq("succeeded"))
        .filter(col("p.received_on").between(from_naive(from), from_naive(to)))
        .get()
        .await?;
    let names: BTreeMap<String, String> = models::Section::query()
        .get()
        .await?
        .into_iter()
        .map(|s| {
            let name = models::localized(&s.name_i18n, locale).unwrap_or_default();
            (s.code, name)
        })
        .collect();
    let totals = by_split(rows);
    Ok(totals
        .into_iter()
        .map(|(section, amount_cents)| SectionRevenue {
            name: section
                .as_ref()
                .and_then(|c| names.get(c).cloned())
                .unwrap_or_else(|| "Ente".into()),
            section,
            amount_cents,
        })
        .collect())
}

/// Incassi di un periodo divisi per sezione. Permesso `payment.record`.
#[utoipa::path(get, path = "/revenue/by-section", tag = "money", params(RevenueQuery),
    security(("session" = [])), responses((status = 200, body = Vec<SectionRevenue>)))]
pub async fn by_section(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<RevenueQuery>,
) -> Result<Json<Vec<SectionRevenue>>, AppError> {
    Ok(Json(compute(&state, &current, &q).await?))
}

/// La tabella degli incassi per sezione, senza permessi né transazione.
pub(crate) async fn revenue_table(
    locale: &str,
    legal_entity_id: Uuid,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Table, AppError> {
    let rows = rows(locale, legal_entity_id, from, to).await?;
    Ok(Table {
        name: format!("incassi-per-sezione-{from}-{to}"),
        headers: ["Sezione", "Codice", "Incassato"]
            .map(String::from)
            .to_vec(),
        rows: rows
            .into_iter()
            .map(|r| {
                vec![
                    Cell::Text(r.name),
                    r.section.map_or(Cell::Empty, Cell::Text),
                    Cell::Text(format!(
                        "{},{:02}",
                        r.amount_cents / 100,
                        r.amount_cents % 100
                    )),
                ]
            })
            .collect(),
        archival: false,
    })
}

/// Gli stessi incassi per sezione come file. Permesso `payment.record`.
#[utoipa::path(get, path = "/revenue/by-section/export", tag = "money", params(RevenueQuery),
    security(("session" = [])),
    responses((status = 200, description = "File", content_type = "application/octet-stream")))]
pub async fn export(
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<RevenueQuery>,
) -> Result<Response, AppError> {
    current.authorize(PaymentPolicy::record, ()).await?;
    let table = revenue_table(
        &current.tenant.default_locale,
        q.legal_entity_id,
        q.from,
        q.to,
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

#[cfg(test)]
mod tests {
    use super::divide;

    #[test]
    fn i_centesimi_non_si_perdono() {
        let shares = [
            (Some("calcio".into()), 3333),
            (Some("basket".into()), 3334),
            (Some("nuoto".into()), 3333),
        ];
        let parts = divide(100, &shares);
        assert_eq!(parts.iter().map(|p| p.1).sum::<i64>(), 100);
        assert_eq!(parts[1].1, 34, "il resto alla quota più grande");
        assert_eq!(
            divide(
                30_000,
                &[(Some("calcio".into()), 6000), (Some("basket".into()), 4000)]
            )[0]
            .1,
            18_000
        );
    }
}

#[derive(Deserialize, utoipa::IntoParams)]
pub struct OverviewQuery {
    pub legal_entity_id: Uuid,
    pub from: NaiveDate,
    pub to: NaiveDate,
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
    State(state): State<AppState>,
    current: CurrentAccount,
    Query(q): Query<OverviewQuery>,
) -> Result<Json<RevenueOverview>, AppError> {
    let collected = compute(
        &state,
        &current,
        &RevenueQuery {
            legal_entity_id: q.legal_entity_id,
            from: q.from,
            to: q.to,
            format: None,
        },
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
        .filter(col("i.due_date").between(from_naive(q.from), from_naive(q.to)))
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
        .bind(q.from)
        .bind(q.to).one()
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

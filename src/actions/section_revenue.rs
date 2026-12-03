//! Incassi per sezione (analisi M5, pacchetto multi-sport): ogni importo incassato su una rata va
//! alla sezione del suo addebito, o si divide secondo la ripartizione che l'addebito ha preso dal
//! listino. I centesimi non si perdono: il resto della divisione va alla quota più grande.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use laravel::db::{self, col};

use crate::error::AppError;
use crate::models;
use crate::support::time::from_naive;
use crate::tabular::{Cell, Table};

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
pub(crate) fn by_split(
    rows: Vec<(i64, Option<String>, Option<Value>)>,
) -> BTreeMap<Option<String>, i64> {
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

/// Incassi del periodo sommati per sezione, senza permessi né transazione.
pub(crate) async fn rows(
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

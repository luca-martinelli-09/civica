//! La quadratura degli incassi di un periodo: atteso e incassato per sezione, con ricevute,
//! storni e rimborsi.

use crate::http::Query;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use std::collections::BTreeMap;

use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::section_revenue as data;
use crate::actions::section_revenue::by_split;
use crate::auth::CurrentAccount;
use crate::http::handlers::section_revenue::compute;
use crate::models::PaymentPolicy;
use crate::support::time::to_naive;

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
pub async fn show(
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
    let expected_rows = data::expected(q.legal_entity_id, q.from, q.to).await?;
    let (
        receipts_cents,
        credit_notes_cents,
        refunded_cents,
        to_credit_cents,
        unreceipted_cents,
        free_cents,
    ) = data::check(q.legal_entity_id, to_naive(q.from), to_naive(q.to)).await?;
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

//! I rendiconti che si compongono dalla prima nota: i movimenti con le loro voci del modello D, il
//! rendiconto per cassa di un esercizio (DM 5 marzo 2020) e ciò che l'ente aggiunge a mano. Le cifre
//! vanno verificate dal commercialista [S].

use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::data::statements as data;
use super::ledger::{self, MovementQuery};
use super::statement_lines::{LINES, LineOrigin, shares};
use crate::error::AppError;
use crate::models::LegalEntity;
use crate::sql::{Fetch as _, Jsonb};
use crate::support::time::from_naive;
use crate::tabular::{Cell, Table};

/// Un movimento fuori dai giroconti, con ciò che serve a dargli una voce.
#[derive(sqlx::FromRow)]
pub(crate) struct Entry {
    pub source: String,
    pub source_id: Uuid,
    pub day: NaiveDate,
    pub amount_cents: i64,
    pub counterpart: Option<String>,
    pub description: String,
    pub nature: Option<String>,
    /// `cash` o `bank`: il conto del movimento.
    pub account_kind: Option<String>,
    cost_center_kind: Option<String>,
    tag_lines: Vec<String>,
    /// Natura e importo di ogni rata pagata dall'incasso.
    pub natures: Jsonb<Vec<(String, i64)>>,
}

impl Entry {
    pub(crate) fn shares(&self) -> Vec<super::statement_lines::Share> {
        shares(
            &self.source,
            self.amount_cents,
            &self.tag_lines,
            self.cost_center_kind.as_deref(),
            &self.natures.0,
        )
    }
}

/// I movimenti (senza i giroconti) coi filtri della prima nota, in ordine di data.
pub(crate) async fn entries(locale: &str, q: &MovementQuery) -> laravel::Result<Vec<Entry>> {
    // SQL: voci dei tag in array e nature delle rate pagate in jsonb, sui movimenti filtrati
    ledger::filtered(
        locale,
        q,
        "select f.source, f.source_id, f.day, f.amount_cents, f.counterpart, f.description, f.nature,
                (select a.kind from cash_account a where a.id = f.cash_account_id) as account_kind,
                (select cc.kind from cost_center cc where cc.id = f.cost_center_id) as cost_center_kind,
                coalesce((select array_agg(t.report_line) from tag t
                          where t.id = any(f.tag_ids) and t.report_line is not null), '{}') as tag_lines,
                coalesce((select jsonb_agg(jsonb_build_array(n.code, n.cents) order by n.code) from (
                    select coalesce(c.revenue_nature_code, '') as code, sum(pa.amount_cents)::bigint as cents
                    from payment_allocation pa
                    join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
                    join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
                    where pa.payment_id = case f.source when 'payment' then f.source_id
                        when 'refund' then (select r.payment_id from refund r where r.id = f.source_id) end
                    group by 1) n), '[]') as natures
         from f where not f.transfer order by f.day, f.source, f.source_id",
    )?
    .all()
    .await
}

/// L'entità, o 404.
pub(crate) async fn entity(id: Uuid) -> laravel::Result<LegalEntity> {
    Ok(LegalEntity::find(id).await?.ok_or(AppError::NotFound)?)
}

/// L'esercizio che comincia nell'anno: dal primo giorno all'ultimo.
pub(crate) fn period(year: i16, start_month: i16) -> Result<(NaiveDate, NaiveDate), AppError> {
    let first = |y: i32| NaiveDate::from_ymd_opt(y, start_month as u32, 1);
    // ogni anno che una data della prima nota può avere: `years` li elenca tutti, anche quelli sbagliati
    (0..=9998)
        .contains(&year)
        .then(|| first(year.into()).zip(first(i32::from(year) + 1)))
        .flatten()
        .map(|(from, next)| (from, next.pred_opt().expect("giorno prima")))
        .ok_or_else(|| ledger::invalid("anno"))
}

/// L'anno come si scrive: `2026`, o `2026/2027` se l'esercizio non comincia a gennaio.
fn year_label(from: NaiveDate, to: NaiveDate) -> String {
    if from.year() == to.year() {
        from.year().to_string()
    } else {
        format!("{}/{}", from.year(), to.year())
    }
}

/// Un importo dell'esercizio e del precedente.
#[derive(Serialize, Clone, Copy, Default, Debug, PartialEq, utoipa::ToSchema)]
pub struct Amounts {
    pub cents: i64,
    pub previous_cents: i64,
}

impl std::ops::Sub for Amounts {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self {
            cents: self.cents - o.cents,
            previous_cents: self.previous_cents - o.previous_cents,
        }
    }
}

impl std::iter::Sum for Amounts {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::default(), |a, b| Self {
            cents: a.cents + b.cents,
            previous_cents: a.previous_cents + b.previous_cents,
        })
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct StatementLine {
    pub code: &'static str,
    pub label: &'static str,
    pub amounts: Amounts,
}

/// Una sezione del modello, con le uscite a sinistra e le entrate a destra.
#[derive(Serialize, utoipa::ToSchema)]
pub struct StatementSection {
    /// `A`–`E`, o `I` per investimenti e finanziamenti.
    pub code: &'static str,
    pub title: &'static str,
    pub outgoing: Vec<StatementLine>,
    pub incoming: Vec<StatementLine>,
    pub outgoing_total: Amounts,
    pub incoming_total: Amounts,
    /// Avanzo o disavanzo; la sezione E non ne ha uno nel modello.
    pub result: Amounts,
}

/// Ciò che il modello chiede e la prima nota non sa.
#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, Default, Clone, utoipa::ToSchema)]
pub struct CashStatementNotes {
    /// Costi figurativi da attività di interesse generale, in centesimi.
    #[validate(min_value(0))]
    #[serde(default)]
    pub figurative_costs_general_cents: i64,
    /// Costi figurativi da attività diverse.
    #[validate(min_value(0))]
    #[serde(default)]
    pub figurative_costs_other_cents: i64,
    /// Proventi figurativi da attività di interesse generale.
    #[validate(min_value(0))]
    #[serde(default)]
    pub figurative_income_general_cents: i64,
    /// Proventi figurativi da attività diverse.
    #[validate(min_value(0))]
    #[serde(default)]
    pub figurative_income_other_cents: i64,
    /// Annotazione sul carattere secondario e strumentale delle attività diverse (art. 13 c. 6 CTS).
    #[validate(max_length(4000))]
    #[serde(default)]
    pub secondary_note: String,
}

/// Il rendiconto per cassa di un esercizio (modello D).
#[derive(Serialize, utoipa::ToSchema)]
pub struct CashStatement {
    pub legal_entity_id: Uuid,
    pub year: i16,
    /// `2026` o `2026/2027`.
    pub year_label: String,
    pub previous_label: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// Le sezioni da A a E.
    pub sections: Vec<StatementSection>,
    pub outgoing_total: Amounts,
    pub incoming_total: Amounts,
    pub result_before_taxes: Amounts,
    pub taxes: Amounts,
    /// Avanzo prima di investimenti e disinvestimenti patrimoniali e finanziamenti.
    pub result_before_investments: Amounts,
    pub investments: StatementSection,
    pub investment_taxes: Amounts,
    pub investment_result: Amounts,
    /// Avanzo o disavanzo complessivo.
    pub result: Amounts,
    /// I saldi a fine esercizio dei conti di cassa.
    pub cash: Amounts,
    /// I saldi a fine esercizio dei conti in banca.
    pub bank: Amounts,
    /// Movimenti dell'esercizio senza una voce, fuori da tutti i totali.
    pub unclassified_count: i64,
    pub unclassified_in_cents: i64,
    pub unclassified_out_cents: i64,
    /// Quanto il rendiconto (coi movimenti senza voce) si scosta dalla variazione dei saldi di cassa
    /// e banca: zero se tutto torna.
    pub difference_cents: i64,
    pub notes: CashStatementNotes,
}

/// Un movimento (o la sua parte) in una voce del rendiconto, o senza voce.
#[derive(Serialize, utoipa::ToSchema)]
pub struct StatementMovement {
    pub source: String,
    pub source_id: Uuid,
    pub day: NaiveDate,
    /// La parte del movimento in questa voce: positiva entrata, negativa uscita.
    pub amount_cents: i64,
    pub counterpart: Option<String>,
    pub description: String,
    /// Natura dell'entrata, dagli addebiti pagati.
    pub nature: Option<String>,
    pub origin: LineOrigin,
}

const SECTIONS: [(&str, &str); 5] = [
    ("A", "Attività di interesse generale"),
    ("B", "Attività diverse"),
    ("C", "Attività di raccolta fondi"),
    ("D", "Attività finanziarie e patrimoniali"),
    ("E", "Supporto generale"),
];

fn cash_key(legal_entity_id: Uuid, year: i16) -> data::Key {
    data::Key {
        legal_entity_id,
        kind: "cash",
        year: Some(year),
        cost_center_id: None,
    }
}

/// Cassa e banca dell'entità alla fine del giorno.
async fn cash_and_bank(locale: &str, entity: Uuid, on: NaiveDate) -> laravel::Result<(i64, i64)> {
    let (rows, _) = ledger::balances(locale, on).await?;
    let sum = |kind: &str| {
        rows.iter()
            .filter(|(r, _)| r.1 == entity && r.2 == kind)
            .map(|(_, balance)| balance)
            .sum()
    };
    Ok((sum("cash"), sum("bank")))
}

pub(crate) async fn cash_statement(
    locale: &str,
    entity: &LegalEntity,
    year: i16,
) -> laravel::Result<CashStatement> {
    let (from, to) = period(year, entity.fiscal_year_start_month)?;
    let (before, before_to) = period(year - 1, entity.fiscal_year_start_month)?;
    let rows = entries(
        locale,
        &MovementQuery {
            from: Some(from_naive(before)),
            to: Some(from_naive(to)),
            legal_entity_id: Some(entity.id),
            ..Default::default()
        },
    )
    .await?;
    let mut totals = std::collections::HashMap::<&str, Amounts>::new();
    let mut missing = std::collections::HashSet::new();
    let (mut missing_in, mut missing_out) = (0, 0);
    for e in &rows {
        let current = e.day >= from;
        for (line, _, cents) in e.shares() {
            match line {
                Some(l) => {
                    let t = totals.entry(l.code).or_default();
                    let cents = if l.side == "in" { cents } else { -cents };
                    *(if current {
                        &mut t.cents
                    } else {
                        &mut t.previous_cents
                    }) += cents;
                }
                None if current => {
                    missing.insert((&e.source, e.source_id));
                    *(if cents > 0 {
                        &mut missing_in
                    } else {
                        &mut missing_out
                    }) += cents.abs();
                }
                None => {}
            }
        }
    }
    let of = |code: &str| totals.get(code).copied().unwrap_or_default();
    let section = |code: &'static str, title: &'static str| {
        let side = |side: &str| -> Vec<StatementLine> {
            LINES
                .iter()
                .filter(|l| l.section == code && l.side == side)
                .map(|l| StatementLine {
                    code: l.code,
                    label: l.label,
                    amounts: of(l.code),
                })
                .collect()
        };
        let (outgoing, incoming) = (side("out"), side("in"));
        let outgoing_total: Amounts = outgoing.iter().map(|l| l.amounts).sum();
        let incoming_total: Amounts = incoming.iter().map(|l| l.amounts).sum();
        StatementSection {
            code,
            title,
            outgoing,
            incoming,
            outgoing_total,
            incoming_total,
            result: incoming_total - outgoing_total,
        }
    };
    let sections: Vec<_> = SECTIONS.map(|(c, t)| section(c, t)).into();
    let outgoing_total: Amounts = sections.iter().map(|s| s.outgoing_total).sum();
    let incoming_total: Amounts = sections.iter().map(|s| s.incoming_total).sum();
    let result_before_taxes = incoming_total - outgoing_total;
    let taxes = of("out.T1");
    let result_before_investments = result_before_taxes - taxes;
    let investments = section(
        "I",
        "Investimenti, disinvestimenti e flussi di capitale di terzi",
    );
    let investment_taxes = of("out.T2");
    let investment_result = investments.result - investment_taxes;
    let result: Amounts = [result_before_investments, investment_result]
        .into_iter()
        .sum();
    let (cash, bank) = cash_and_bank(locale, entity.id, to).await?;
    let (cash_before, bank_before) = cash_and_bank(locale, entity.id, before_to).await?;
    let change = cash + bank - cash_before - bank_before;
    let notes = data::load(cash_key(entity.id, year))
        .await?
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default();
    Ok(CashStatement {
        legal_entity_id: entity.id,
        year,
        year_label: year_label(from, to),
        previous_label: year_label(before, before_to),
        from,
        to,
        sections,
        outgoing_total,
        incoming_total,
        result_before_taxes,
        taxes,
        result_before_investments,
        investments,
        investment_taxes,
        investment_result,
        result,
        cash: Amounts {
            cents: cash,
            previous_cents: cash_before,
        },
        bank: Amounts {
            cents: bank,
            previous_cents: bank_before,
        },
        unclassified_count: missing.len() as i64,
        unclassified_in_cents: missing_in,
        unclassified_out_cents: missing_out,
        difference_cents: result.cents + missing_in - missing_out - change,
        notes,
    })
}

/// Un esercizio con dei movimenti.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct CashStatementYear {
    pub legal_entity_id: Uuid,
    pub legal_entity_name: String,
    /// L'anno in cui comincia l'esercizio.
    pub year: i16,
    /// Entrate e uscite di tutti i movimenti, anche quelli senza voce.
    pub in_cents: i64,
    pub out_cents: i64,
}

/// Gli esercizi con dei movimenti, dal più recente.
pub(crate) async fn years(locale: &str) -> laravel::Result<Vec<CashStatementYear>> {
    // SQL: somme filtrate per esercizio, che comincia nel mese dell'entità
    ledger::filtered(
        locale,
        &MovementQuery::default(),
        "select e.id as legal_entity_id, e.name as legal_entity_name,
                extract(year from f.day - make_interval(months => e.fiscal_year_start_month - 1))::smallint as year,
                coalesce(sum(f.amount_cents) filter (where f.amount_cents > 0), 0)::bigint as in_cents,
                coalesce(-sum(f.amount_cents) filter (where f.amount_cents < 0), 0)::bigint as out_cents
         from f join legal_entity e on e.id = f.legal_entity_id
         where not f.transfer group by 1, 2, 3 order by 3 desc, lower(e.name)",
    )?
    .all()
    .await
}

pub(crate) async fn save_cash_notes(
    entity: Uuid,
    year: i16,
    notes: &CashStatementNotes,
) -> laravel::Result<()> {
    data::save(cash_key(entity, year), &json!(notes)).await
}

/// I movimenti dell'esercizio in una voce; senza voce, quelli da classificare.
pub(crate) async fn line_movements(
    locale: &str,
    entity: &LegalEntity,
    year: i16,
    line: Option<&str>,
) -> laravel::Result<Vec<StatementMovement>> {
    let (from, to) = period(year, entity.fiscal_year_start_month)?;
    let rows = entries(
        locale,
        &MovementQuery {
            from: Some(from_naive(from)),
            to: Some(from_naive(to)),
            legal_entity_id: Some(entity.id),
            ..Default::default()
        },
    )
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|e| {
            let mine: Vec<_> = e
                .shares()
                .into_iter()
                .filter(|(l, ..)| l.map(|l| l.code) == line)
                .collect();
            let origin = mine.first()?.1;
            Some(StatementMovement {
                amount_cents: mine.iter().map(|s| s.2).sum(),
                origin,
                source: e.source,
                source_id: e.source_id,
                day: e.day,
                counterpart: e.counterpart,
                description: e.description,
                nature: e.nature,
            })
        })
        .collect())
}

/// Il rendiconto come tabella: una riga per voce, coi totali del modello.
pub(crate) fn cash_table(s: &CashStatement) -> Table {
    let mut rows: Vec<Vec<Cell>> = vec![];
    let mut push = |section: &str, side: &str, label: &str, a: Amounts| {
        rows.push(vec![
            Cell::Text(section.into()),
            Cell::Text(side.into()),
            Cell::Text(label.into()),
            Cell::Money(a.cents),
            Cell::Money(a.previous_cents),
        ]);
    };
    let sections = |s: &StatementSection, push: &mut dyn FnMut(&str, &str, &str, Amounts)| {
        let title = if s.code == "I" {
            s.title.to_owned()
        } else {
            format!("{}) {}", s.code, s.title)
        };
        for (side, lines, total) in [
            ("Uscite", &s.outgoing, s.outgoing_total),
            ("Entrate", &s.incoming, s.incoming_total),
        ] {
            for l in lines {
                push(&title, side, l.label, l.amounts);
            }
            push(&title, side, "Totale", total);
        }
        push(&title, "", "Avanzo/disavanzo", s.result);
    };
    for x in &s.sections {
        sections(x, &mut push);
    }
    for (label, a) in [
        ("Totale uscite della gestione", s.outgoing_total),
        ("Totale entrate della gestione", s.incoming_total),
        (
            "Avanzo/disavanzo d'esercizio prima delle imposte",
            s.result_before_taxes,
        ),
        ("Imposte", s.taxes),
        (
            "Avanzo/disavanzo d'esercizio prima di investimenti e disinvestimenti patrimoniali, e finanziamenti",
            s.result_before_investments,
        ),
    ] {
        push("Riepilogo", "", label, a);
    }
    sections(&s.investments, &mut push);
    for (label, a) in [
        (
            "Imposte su investimenti e disinvestimenti",
            s.investment_taxes,
        ),
        (
            "Avanzo/disavanzo da investimenti e disinvestimenti patrimoniali e finanziamenti",
            s.investment_result,
        ),
        ("Avanzo/disavanzo complessivo", s.result),
        ("Cassa", s.cash),
        ("Depositi bancari e postali", s.bank),
    ] {
        push("Riepilogo", "", label, a);
    }
    let missing = s.unclassified_in_cents - s.unclassified_out_cents;
    if s.unclassified_count > 0 {
        push(
            "Da classificare",
            "",
            &format!("{} movimenti senza voce", s.unclassified_count),
            Amounts {
                cents: missing,
                previous_cents: 0,
            },
        );
    }
    Table {
        name: format!("rendiconto-per-cassa-{}", s.year_label.replace('/', "-")),
        headers: vec![
            "Sezione".into(),
            "Lato".into(),
            "Voce".into(),
            s.year_label.clone(),
            s.previous_label.clone(),
        ],
        rows,
        archival: false,
    }
}

/// Un PDF sulla carta intestata dell'entità, da scaricare.
pub(crate) async fn letterhead_pdf(
    tenant: &crate::tenancy::Tenant,
    pdf_service: Option<&str>,
    entity: Uuid,
    html: &str,
    key: &str,
    value: Value,
    name: &str,
) -> Result<axum::response::Response, AppError> {
    let mut page =
        super::document_templates::context_for(tenant, "receipt", None, Some(entity), "").await?;
    page[key] = value;
    let (html, paper) = crate::layouts::on_letterhead(html, &page, None).await?;
    let bytes = crate::pdf::render(pdf_service, html, paper, false).await?;
    crate::tabular::file(bytes, "application/pdf", &format!("{name}.pdf"))
}

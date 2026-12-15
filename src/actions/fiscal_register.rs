//! Il riepilogo per il commercialista: i documenti fiscali emessi in un periodo (ricevute,
//! ricevute per erogazioni liberali, fatture, note di credito) e le loro serie, con i totali e il
//! controllo che i numeri siano progressivi e senza buchi.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

use crate::actions::invoices::{CREDIT_NOTE_SERIES, InvoiceLine, summary};
use crate::actions::receipts::method_it;
use crate::error::AppError;
use crate::sql::Fetch as _;
use crate::tabular::{Cell, Table};

/// Numeri mancanti consecutivi, estremi compresi.
#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct NumberRange {
    pub from: i32,
    pub to: i32,
}

/// Una serie di documenti con almeno un documento nel periodo. Il controllo dei numeri guarda
/// tutta la serie dell'anno, anche fuori dal periodo.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FiscalSeries {
    pub legal_entity_id: Uuid,
    pub legal_entity: String,
    /// `receipt`, `donation_receipt`, `invoice`, `credit_note`.
    pub kind: String,
    /// Il prefisso, vuoto se non c'è; `fe` per le note di credito elettroniche.
    pub series: String,
    pub year: i16,
    /// Documenti del periodo.
    pub count: i64,
    /// Primo numero del periodo.
    pub first: i32,
    /// Ultimo numero del periodo.
    pub last: i32,
    /// Totale del periodo; negativo per le note di credito.
    pub total_cents: i64,
    /// Il primo numero dell'anno: più di 1 se la serie è partita da un numero scelto.
    pub starts_at: i32,
    /// I numeri saltati fra il primo e l'ultimo dell'anno.
    #[sqlx(json)]
    pub missing: Vec<NumberRange>,
    /// Documenti con una data precedente a quella del numero prima.
    pub out_of_order: i64,
}

/// Le serie con documenti nel periodo, per entità (o di una sola).
pub(crate) async fn series(
    legal_entity_id: Option<Uuid>,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<FiscalSeries>, AppError> {
    // SQL: il documento precedente della serie con `lag`, aggregati filtrati e i buchi in un jsonb
    Ok(crate::sql::query(
        "with d as (
             select d.legal_entity_id, d.kind, d.series, d.year, d.number, d.issued_on, d.total_cents,
                    d.issued_on between $2 and $3 as inside,
                    lag(d.number) over w as previous, lag(d.issued_on) over w as previous_on
             from fiscal_document d
             where ($1::uuid is null or d.legal_entity_id = $1)
               and d.year between extract(year from $2) and extract(year from $3)
             window w as (partition by d.legal_entity_id, d.kind, d.series, d.year order by d.number)
         )
         select d.legal_entity_id, e.name as legal_entity, d.kind, d.series, d.year,
                count(*) filter (where inside) as count,
                min(d.number) filter (where inside) as first,
                max(d.number) filter (where inside) as last,
                (sum(d.total_cents) filter (where inside))::bigint as total_cents,
                min(d.number) as starts_at,
                coalesce(jsonb_agg(jsonb_build_object('from', previous + 1, 'to', d.number - 1) order by d.number)
                         filter (where d.number > previous + 1), '[]') as missing,
                count(*) filter (where d.issued_on < previous_on) as out_of_order
         from d join legal_entity e on e.id = d.legal_entity_id
         group by d.legal_entity_id, e.name, d.kind, d.series, d.year
         having count(*) filter (where inside) > 0
         order by e.name, d.year, array_position(array['receipt', 'donation_receipt', 'invoice', 'credit_note'], d.kind), d.series",
    )
    .bind(legal_entity_id)
    .bind(from)
    .bind(to)
    .all()
    .await?)
}

fn kind_it(kind: &str) -> &'static str {
    match kind {
        "receipt" => "Ricevuta",
        "donation_receipt" => "Ricevuta per erogazione liberale",
        "invoice" => "Fattura",
        _ => "Nota di credito",
    }
}

/// I numeri mancanti come si leggono: "3, 7-9".
fn ranges(missing: &[NumberRange]) -> String {
    missing
        .iter()
        .map(|r| {
            if r.from == r.to {
                r.from.to_string()
            } else {
                format!("{}-{}", r.from, r.to)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Le serie del periodo come tabella, una riga per serie con i totali e i numeri mancanti.
pub(crate) async fn series_table(
    legal_entity_id: Option<Uuid>,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Table, AppError> {
    let rows = series(legal_entity_id, from, to).await?;
    Ok(Table {
        name: format!("serie-documenti-fiscali-{from}-{to}"),
        headers: [
            "Entità",
            "Tipo",
            "Serie",
            "Anno",
            "Dal numero",
            "Al numero",
            "Documenti",
            "Totale",
            "Primo numero dell'anno",
            "Numeri mancanti",
            "Date non in ordine",
        ]
        .map(String::from)
        .to_vec(),
        rows: rows
            .into_iter()
            .map(|s| {
                vec![
                    Cell::Text(s.legal_entity),
                    Cell::Text(kind_it(&s.kind).into()),
                    shown_series(&s.series),
                    Cell::Text(s.year.to_string()),
                    Cell::Text(s.first.to_string()),
                    Cell::Text(s.last.to_string()),
                    Cell::Text(s.count.to_string()),
                    Cell::Money(s.total_cents),
                    Cell::Text(s.starts_at.to_string()),
                    Cell::Text(if s.missing.is_empty() {
                        "nessuno".into()
                    } else {
                        ranges(&s.missing)
                    }),
                    Cell::Text(s.out_of_order.to_string()),
                ]
            })
            .collect(),
        archival: false,
    })
}

/// La serie come si legge: niente per quella senza prefisso.
fn shown_series(series: &str) -> Cell {
    match series {
        "" => Cell::Empty,
        CREDIT_NOTE_SERIES => Cell::Text("elettroniche".into()),
        s => Cell::Text(s.into()),
    }
}

#[derive(sqlx::FromRow)]
struct Document {
    legal_entity: String,
    kind: String,
    series: String,
    number: String,
    issued_on: NaiveDate,
    recipient: Value,
    lines: Value,
    method: Option<String>,
    total_cents: i64,
    related: Option<String>,
}

/// I documenti fiscali del periodo come tabella, in ordine di entità, tipo, serie e numero.
pub(crate) async fn documents_table(
    legal_entity_id: Option<Uuid>,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Table, AppError> {
    // SQL: il numero da `document_label`, l'incasso e il documento collegato in due join
    let rows: Vec<Document> = crate::sql::query(
        "select e.name as legal_entity, d.kind, d.series,
                case d.kind when 'credit_note' then 'NC' else '' end || document_label(d.series, d.year, d.number) as number,
                d.issued_on, d.recipient, d.lines, p.method, d.total_cents,
                document_label(r.series, r.year, r.number) as related
         from fiscal_document d
         join legal_entity e on e.id = d.legal_entity_id
         left join payment p on p.id = d.payment_id
         left join fiscal_document r on r.id = d.related_document_id
         where ($1::uuid is null or d.legal_entity_id = $1) and d.issued_on between $2 and $3
         order by e.name, d.year, array_position(array['receipt', 'donation_receipt', 'invoice', 'credit_note'], d.kind), d.series, d.number",
    )
    .bind(legal_entity_id)
    .bind(from)
    .bind(to)
    .all()
    .await?;
    let text = |v: &Value, keys: &[&str]| {
        Cell::from(
            keys.iter()
                .find_map(|k| v[*k].as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
        )
    };
    Ok(Table {
        name: format!("documenti-fiscali-{from}-{to}"),
        headers: [
            "Entità",
            "Tipo",
            "Serie",
            "Numero",
            "Data",
            "Intestatario",
            "Codice fiscale",
            "Partita IVA",
            "Descrizione",
            "Pagamento",
            "Imponibile",
            "IVA",
            "Totale",
            "Riferito a",
        ]
        .map(String::from)
        .to_vec(),
        rows: rows
            .into_iter()
            .map(|d| {
                let electronic = d.kind == "invoice" || d.series == CREDIT_NOTE_SERIES;
                // ricevute e loro storni non hanno IVA: imponibile e imposta restano vuoti
                let (taxable, vat) = if electronic {
                    let lines: Vec<InvoiceLine> = serde_json::from_value(d.lines.clone())
                        .map_err(|e| AppError::Internal(format!("righe di {}: {e}", d.number)))?;
                    let vat: i64 = summary(&lines).iter().map(|s| s.3).sum();
                    let vat = if d.total_cents < 0 { -vat } else { vat };
                    (Cell::Money(d.total_cents - vat), Cell::Money(vat))
                } else {
                    (Cell::Empty, Cell::Empty)
                };
                let descriptions: Vec<&str> = d
                    .lines
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|l| l["description"].as_str())
                    .collect();
                Ok(vec![
                    Cell::Text(d.legal_entity),
                    Cell::Text(kind_it(&d.kind).into()),
                    shown_series(&d.series),
                    Cell::Text(d.number),
                    Cell::Date(d.issued_on),
                    text(&d.recipient, &["full_name", "name"]),
                    text(&d.recipient, &["tax_code"]),
                    text(&d.recipient, &["vat_number"]),
                    Cell::Text(descriptions.join("; ")),
                    d.method
                        .map_or(Cell::Empty, |m| Cell::Text(method_it(&m).into())),
                    taxable,
                    vat,
                    Cell::Money(d.total_cents),
                    d.related.into(),
                ])
            })
            .collect::<Result<_, AppError>>()?,
        archival: false,
    })
}

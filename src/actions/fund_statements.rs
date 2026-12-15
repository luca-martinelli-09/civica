//! I rendiconti di fondi con una destinazione: il 5 per mille (DD 257 del 15 ottobre 2026, modelli A
//! e B) e le raccolte pubbliche occasionali (art. 87 c. 6 CTS, DM 9 giugno 2022). I movimenti
//! vengono dalla prima nota, testi e voci scelte da `financial_statement`. Le cifre e i moduli
//! ufficiali restano da verificare col commercialista [S].

use std::collections::HashMap;

use chrono::{Months, NaiveDate};
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use super::data::statements as data;
use super::ledger::{self, MovementQuery};
use super::statements::{Entry, entries};
use crate::error::AppError;
use crate::sql::Fetch as _;
use crate::support::time::{from_naive, to_naive};
use crate::tabular::{Cell, Table};

/// Una voce col suo importo.
#[derive(Serialize, utoipa::ToSchema)]
pub struct FundLine {
    pub code: &'static str,
    pub label: &'static str,
    pub cents: i64,
}

const SET_ASIDE: &str = "5";

/// Le voci del modello A del 5 per mille; nel modello B ci sono tutte tranne l'accantonamento.
const FIVE_LINES: [(&str, &str); 9] = [
    ("1", "Risorse umane"),
    ("2", "Spese di funzionamento"),
    ("3", "Spese per acquisto beni e servizi"),
    (
        "4.1",
        "Acquisto di beni o servizi strumentali oggetto di donazione",
    ),
    (
        "4.2",
        "Erogazioni a proprie articolazioni territoriali e a soggetti collegati o affiliati",
    ),
    ("4.3", "Erogazioni ad enti terzi"),
    ("4.4", "Erogazioni a persone fisiche"),
    ("4.5", "Altre spese per attività di interesse generale"),
    (SET_ASIDE, "Accantonamento"),
];

/// Una spesa imputata al 5 per mille, per intero o in parte.
#[laravel::input]
#[derive(Serialize, Clone, utoipa::ToSchema)]
pub struct FivePerThousandItem {
    pub source: String,
    pub source_id: Uuid,
    /// `1`, `2`, `3`, `4.1`–`4.5`.
    pub line: String,
    pub amount_cents: i64,
    /// Pagata con l'accantonamento (modello B).
    #[serde(default)]
    pub set_aside: bool,
}

/// Ciò che si scrive nel rendiconto del 5 per mille.
#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, Clone, utoipa::ToSchema)]
pub struct FivePerThousandInput {
    #[schema(value_type = NaiveDate)]
    pub received_on: laravel::time::civil::Date,
    pub received_cents: i64,
    #[validate(max_length(200))]
    #[serde(default)]
    pub representative: String,
    #[validate(max_length(16))]
    #[serde(default)]
    pub representative_tax_code: String,
    /// Somma accantonata, da spendere entro 36 mesi.
    #[serde(default)]
    pub set_aside_cents: i64,
    /// Relazione illustrativa, prima parte: chi è l'ente.
    #[validate(max_length(10000))]
    #[serde(default)]
    pub presentation: String,
    /// Relazione illustrativa, seconda parte: cosa si è fatto con la somma.
    #[validate(max_length(20000))]
    #[serde(default)]
    pub report: String,
    #[serde(default)]
    pub items: Vec<FivePerThousandItem>,
}

/// Una spesa che si può imputare, o già imputata.
#[derive(Serialize, utoipa::ToSchema)]
pub struct FundExpense {
    pub source: String,
    pub source_id: Uuid,
    pub day: NaiveDate,
    pub counterpart: Option<String>,
    pub description: String,
    /// L'uscita intera, positiva.
    pub movement_cents: i64,
    /// Voce e importo imputato, se è nel rendiconto.
    pub line: Option<String>,
    pub amount_cents: i64,
    pub set_aside: bool,
}

/// Il rendiconto del 5 per mille di un anno finanziario.
#[derive(Serialize, utoipa::ToSchema)]
pub struct FivePerThousandStatement {
    pub legal_entity_id: Uuid,
    /// Anno finanziario.
    pub year: i16,
    pub received_on: NaiveDate,
    pub received_cents: i64,
    pub representative: String,
    pub representative_tax_code: String,
    pub set_aside_cents: i64,
    pub presentation: String,
    pub report: String,
    /// Modello A: le voci con l'accantonamento.
    pub lines: Vec<FundLine>,
    pub total_cents: i64,
    /// Quanto resta da rendicontare.
    pub remaining_cents: i64,
    /// Modello B: le spese pagate con l'accantonamento.
    pub set_aside_lines: Vec<FundLine>,
    pub set_aside_total_cents: i64,
    /// Entro quando si spende e si rendiconta: un anno dall'incasso.
    pub due_on: NaiveDate,
    /// Entro quando si spende l'accantonamento: 36 mesi dall'incasso.
    pub set_aside_due_on: NaiveDate,
    /// Da 20.000 € si trasmette al Ministero e si pubblica.
    pub must_transmit: bool,
    /// Le spese imputate.
    pub items: Vec<FundExpense>,
    /// Le altre uscite dell'ente, da un anno prima dell'incasso a 36 mesi dopo.
    pub candidates: Vec<FundExpense>,
}

/// Un incasso del 5 per mille in prima nota.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FivePerThousandReceipt {
    pub legal_entity_id: Uuid,
    pub received_on: NaiveDate,
    pub amount_cents: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct FivePerThousandYear {
    pub legal_entity_id: Uuid,
    pub year: i16,
    pub received_on: NaiveDate,
    pub received_cents: i64,
    /// Spese imputate più l'accantonamento.
    pub total_cents: i64,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct FivePerThousandList {
    pub statements: Vec<FivePerThousandYear>,
    /// Gli incassi del 5 per mille, dal più recente, per cominciare un rendiconto.
    pub receipts: Vec<FivePerThousandReceipt>,
}

fn five_key(legal_entity_id: Uuid, year: i16) -> data::Key {
    data::Key {
        legal_entity_id,
        kind: "five_per_thousand",
        year: Some(year),
        cost_center_id: None,
    }
}

fn parse<T: serde::de::DeserializeOwned>(value: serde_json::Value) -> Result<T, AppError> {
    serde_json::from_value(value).map_err(|e| AppError::Internal(e.to_string()))
}

fn spent(d: &FivePerThousandInput) -> i64 {
    let items: i64 = d
        .items
        .iter()
        .filter(|i| !i.set_aside)
        .map(|i| i.amount_cents)
        .sum();
    items + d.set_aside_cents
}

pub(crate) async fn five_list() -> laravel::Result<FivePerThousandList> {
    let statements = data::saved("five_per_thousand")
        .await?
        .into_iter()
        .map(|(legal_entity_id, year, value)| {
            let d: FivePerThousandInput = parse(value.0)?;
            Ok(FivePerThousandYear {
                legal_entity_id,
                year: year.unwrap_or_default(),
                received_on: to_naive(d.received_on),
                received_cents: d.received_cents,
                total_cents: spent(&d),
            })
        })
        .collect::<Result<_, AppError>>()?;
    // SQL: somma per incasso delle rate di quella natura
    let receipts = crate::sql::query(
        "select p.legal_entity_id, p.received_on, sum(pa.amount_cents)::bigint as amount_cents
         from payment p
         join payment_allocation pa on pa.tenant_id = p.tenant_id and pa.payment_id = p.id
         join installment i on i.tenant_id = pa.tenant_id and i.id = pa.installment_id
         join charge c on c.tenant_id = i.tenant_id and c.id = i.charge_id
         where p.status = 'succeeded' and c.revenue_nature_code = 'five_per_thousand'
         group by p.id, p.legal_entity_id, p.received_on order by p.received_on desc",
    )
    .all()
    .await?;
    Ok(FivePerThousandList {
        statements,
        receipts,
    })
}

/// `n` mesi dopo (o prima, se negativo).
fn months(day: NaiveDate, n: i32) -> Result<NaiveDate, AppError> {
    let by = Months::new(n.unsigned_abs());
    if n < 0 {
        day.checked_sub_months(by)
    } else {
        day.checked_add_months(by)
    }
    .ok_or_else(|| ledger::invalid("data d'incasso"))
}

/// Le uscite che il 5 per mille può coprire.
async fn expenses(
    locale: &str,
    legal_entity: Uuid,
    received: NaiveDate,
) -> laravel::Result<Vec<Entry>> {
    let q = MovementQuery {
        from: Some(from_naive(months(received, -12)?)),
        to: Some(from_naive(months(received, 36)?)),
        legal_entity_id: Some(legal_entity),
        direction: Some("out".into()),
        ..Default::default()
    };
    let rows = entries(locale, &q).await?;
    Ok(rows.into_iter().filter(|e| e.source != "refund").collect())
}

pub(crate) async fn save_five(
    locale: &str,
    legal_entity: Uuid,
    year: i16,
    d: &FivePerThousandInput,
) -> laravel::Result<()> {
    if !(2006..=2100).contains(&year) {
        return Err(ledger::invalid("anno finanziario").into());
    }
    if d.received_cents <= 0 || d.set_aside_cents < 0 {
        return Err(ledger::invalid("importo ricevuto e accantonamento").into());
    }
    if spent(d) > d.received_cents {
        return Err(ledger::invalid("le spese superano la somma ricevuta").into());
    }
    let set_aside: i64 = d
        .items
        .iter()
        .filter(|i| i.set_aside)
        .map(|i| i.amount_cents)
        .sum();
    if set_aside > d.set_aside_cents {
        return Err(ledger::invalid("le spese superano la somma accantonata").into());
    }
    let available: HashMap<(String, Uuid), i64> =
        expenses(locale, legal_entity, to_naive(d.received_on))
            .await?
            .into_iter()
            .map(|e| ((e.source, e.source_id), -e.amount_cents))
            .collect();
    let mut seen = std::collections::HashSet::new();
    for i in &d.items {
        let known = FIVE_LINES
            .iter()
            .any(|(c, _)| *c == i.line && *c != SET_ASIDE);
        let fits = available
            .get(&(i.source.clone(), i.source_id))
            .is_some_and(|max| i.amount_cents > 0 && i.amount_cents <= *max);
        if !known || !fits || !seen.insert((&i.source, i.source_id)) {
            return Err(ledger::invalid("voce o importo di una spesa").into());
        }
    }
    data::save(five_key(legal_entity, year), &json!(d)).await
}

pub(crate) async fn delete_five(legal_entity: Uuid, year: i16) -> laravel::Result<()> {
    if data::delete(five_key(legal_entity, year)).await? == 0 {
        return Err(AppError::NotFound.into());
    }
    Ok(())
}

pub(crate) async fn five(
    locale: &str,
    legal_entity: Uuid,
    year: i16,
) -> laravel::Result<FivePerThousandStatement> {
    let saved = data::load(five_key(legal_entity, year))
        .await?
        .ok_or(AppError::NotFound)?;
    let d: FivePerThousandInput = parse(saved)?;
    let received_on = to_naive(d.received_on);
    let (items, candidates): (Vec<_>, Vec<_>) = expenses(locale, legal_entity, received_on)
        .await?
        .into_iter()
        .map(|e| {
            let item = d
                .items
                .iter()
                .find(|i| i.source == e.source && i.source_id == e.source_id);
            FundExpense {
                source: e.source,
                source_id: e.source_id,
                day: e.day,
                counterpart: e.counterpart,
                description: e.description,
                movement_cents: -e.amount_cents,
                line: item.map(|i| i.line.clone()),
                amount_cents: item.map_or(0, |i| i.amount_cents),
                set_aside: item.is_some_and(|i| i.set_aside),
            }
        })
        .partition(|e| e.line.is_some());
    // dalle spese che ci sono ancora: una tolta dalla prima nota esce anche dal rendiconto
    let lines = |set_aside: bool| -> Vec<FundLine> {
        FIVE_LINES
            .iter()
            .filter(|(code, _)| !set_aside || *code != SET_ASIDE)
            .map(|(code, label)| FundLine {
                code,
                label,
                cents: if *code == SET_ASIDE {
                    d.set_aside_cents
                } else {
                    items
                        .iter()
                        .filter(|i| i.set_aside == set_aside && i.line.as_deref() == Some(code))
                        .map(|i| i.amount_cents)
                        .sum()
                },
            })
            .collect()
    };
    let (main, aside) = (lines(false), lines(true));
    let total_cents: i64 = main.iter().map(|l| l.cents).sum();
    Ok(FivePerThousandStatement {
        legal_entity_id: legal_entity,
        year,
        received_on,
        received_cents: d.received_cents,
        representative: d.representative.clone(),
        representative_tax_code: d.representative_tax_code.clone(),
        set_aside_cents: d.set_aside_cents,
        presentation: d.presentation.clone(),
        report: d.report.clone(),
        total_cents,
        remaining_cents: d.received_cents - total_cents,
        set_aside_total_cents: aside.iter().map(|l| l.cents).sum(),
        lines: main,
        set_aside_lines: aside,
        due_on: months(received_on, 12)?,
        set_aside_due_on: months(received_on, 36)?,
        must_transmit: d.received_cents >= 2_000_000,
        items,
        candidates,
    })
}

/// L'elenco dei giustificativi da allegare al rendiconto.
pub(crate) fn five_table(s: &FivePerThousandStatement) -> Table {
    Table {
        name: format!("cinque-per-mille-{}", s.year),
        headers: [
            "Voce di spesa",
            "Data di pagamento",
            "Importo imputato al 5 per mille",
            "Importo della spesa",
            "Fornitore",
            "Descrizione",
            "Modello",
        ]
        .map(String::from)
        .to_vec(),
        rows: s
            .items
            .iter()
            .map(|i| {
                vec![
                    i.line.clone().into(),
                    Cell::Date(i.day),
                    Cell::Money(i.amount_cents),
                    Cell::Money(i.movement_cents),
                    i.counterpart.clone().into(),
                    Cell::Text(i.description.clone()),
                    Cell::Text(
                        if i.set_aside {
                            "B (accantonamento)"
                        } else {
                            "A"
                        }
                        .into(),
                    ),
                ]
            })
            .collect(),
        archival: false,
    }
}

const IN_KIND: &str = "a2";

/// Le voci del rendiconto della raccolta: `a…` entrate, `b…` uscite.
const FUNDRAISING_LINES: [(&str, &str); 10] = [
    ("a1", "Liberalità monetarie"),
    (IN_KIND, "Valore di mercato delle liberalità non monetarie"),
    ("a3", "Altri proventi"),
    ("b1", "Oneri per acquisto di beni"),
    ("b2", "Oneri per acquisto di servizi"),
    (
        "b3",
        "Oneri per noleggi, affitti o utilizzo di attrezzature",
    ),
    ("b4", "Oneri promozionali per la raccolta"),
    ("b5", "Oneri per lavoro dipendente o autonomo"),
    ("b6", "Oneri per rimborsi a volontari"),
    ("b7", "Altri oneri"),
];

/// La voce scelta per un movimento della raccolta.
#[laravel::input]
#[derive(Serialize, Clone, utoipa::ToSchema)]
pub struct FundraisingItem {
    pub source: String,
    pub source_id: Uuid,
    /// `a1`, `a3` per le entrate, `b1`–`b7` per le uscite.
    pub line: String,
}

/// Ciò che si scrive nel rendiconto di una raccolta.
#[laravel::input]
#[validate(anyone)]
#[derive(Serialize, Clone, Default, utoipa::ToSchema)]
pub struct FundraisingInput {
    /// La celebrazione, ricorrenza o campagna di sensibilizzazione.
    #[validate(max_length(1000))]
    #[serde(default)]
    pub occasion: String,
    #[validate(max_length(200))]
    #[serde(default)]
    pub event_name: String,
    #[schema(value_type = Option<NaiveDate>)]
    pub from: Option<laravel::time::civil::Date>,
    #[schema(value_type = Option<NaiveDate>)]
    pub to: Option<laravel::time::civil::Date>,
    /// Valore di mercato dei beni ricevuti in dono.
    #[serde(default)]
    pub in_kind_cents: i64,
    /// Relazione illustrativa.
    #[validate(max_length(20000))]
    #[serde(default)]
    pub report: String,
    /// A quale attività di interesse generale vanno i fondi.
    #[validate(max_length(4000))]
    #[serde(default)]
    pub purpose: String,
    #[serde(default)]
    pub items: Vec<FundraisingItem>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct FundraisingMovement {
    pub source: String,
    pub source_id: Uuid,
    pub day: NaiveDate,
    pub counterpart: Option<String>,
    pub description: String,
    /// Positivo entrata, negativo uscita.
    pub amount_cents: i64,
    pub line: String,
    /// La voce è quella proposta, nessuno l'ha scelta.
    pub proposed: bool,
}

/// Il rendiconto di una raccolta pubblica occasionale.
#[derive(Serialize, utoipa::ToSchema)]
pub struct FundraisingStatement {
    pub legal_entity_id: Uuid,
    pub cost_center_id: Uuid,
    pub name: String,
    pub occasion: String,
    pub event_name: String,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub in_kind_cents: i64,
    pub report: String,
    pub purpose: String,
    pub lines: Vec<FundLine>,
    /// Totale a): entrate, coi beni ricevuti.
    pub in_cents: i64,
    /// Totale b): uscite.
    pub out_cents: i64,
    pub result_cents: i64,
    /// Entrate in contanti, sul conto in banca e altrove.
    pub cash_in_cents: i64,
    pub bank_in_cents: i64,
    pub other_in_cents: i64,
    pub movements: Vec<FundraisingMovement>,
}

/// Una raccolta fondi (un centro di costo) con le sue cifre in prima nota.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct FundraisingSummary {
    pub cost_center_id: Uuid,
    pub name: String,
    /// Assente se non ci sono ancora movimenti.
    pub legal_entity_id: Option<Uuid>,
    pub first_day: Option<NaiveDate>,
    pub last_day: Option<NaiveDate>,
    pub in_cents: i64,
    pub out_cents: i64,
}

/// Le raccolte fondi, dalla più recente; una con movimenti di due entità ha due righe.
pub(crate) async fn fundraising_list(locale: &str) -> laravel::Result<Vec<FundraisingSummary>> {
    // SQL: somme filtrate per centro di costo; i rimborsi tolgono dalle entrate
    ledger::filtered(
        locale,
        &MovementQuery::default(),
        "select cc.id as cost_center_id, cc.name, f.legal_entity_id,
                min(f.day) as first_day, max(f.day) as last_day,
                coalesce(sum(f.amount_cents) filter (where f.amount_cents > 0 or f.source = 'refund'), 0)::bigint as in_cents,
                coalesce(-sum(f.amount_cents) filter (where f.amount_cents < 0 and f.source <> 'refund'), 0)::bigint as out_cents
         from cost_center cc left join f on f.cost_center_id = cc.id and not f.transfer
         where cc.kind = 'fundraising' group by cc.id, cc.name, f.legal_entity_id
         order by max(f.day) desc nulls first, lower(cc.name)",
    )?
    .all()
    .await
}

/// La voce proposta per un movimento della raccolta.
fn proposed(e: &Entry) -> &'static str {
    let gift = |n: &str| ["donation", "fundraising"].contains(&n);
    match e.source.as_str() {
        "compensation" => "b5",
        "expense_claim" => "b6",
        "payment" | "refund" if !e.natures.0.iter().all(|(n, _)| gift(n)) => "a3",
        "payment" | "refund" => "a1",
        _ if e.amount_cents > 0 => "a1",
        _ => "b7",
    }
}

/// Entrata della raccolta (o rimborso di un'entrata), non uscita.
fn incoming(source: &str, cents: i64) -> bool {
    cents > 0 || source == "refund"
}

fn fundraising_key(legal_entity_id: Uuid, cost_center: Uuid) -> data::Key {
    data::Key {
        legal_entity_id,
        kind: "fundraising",
        year: None,
        cost_center_id: Some(cost_center),
    }
}

/// Il centro di costo, se è una raccolta fondi.
async fn fundraiser(cost_center: Uuid) -> laravel::Result<crate::models::CostCenter> {
    Ok(crate::models::CostCenter::find(cost_center)
        .await?
        .filter(|c| c.kind == "fundraising")
        .ok_or(AppError::NotFound)?)
}

async fn fundraising_entries(
    locale: &str,
    legal_entity: Uuid,
    cost_center: Uuid,
) -> laravel::Result<Vec<Entry>> {
    entries(
        locale,
        &MovementQuery {
            legal_entity_id: Some(legal_entity),
            cost_center_id: Some(cost_center),
            ..Default::default()
        },
    )
    .await
}

pub(crate) async fn save_fundraising(
    locale: &str,
    legal_entity: Uuid,
    cost_center: Uuid,
    d: &FundraisingInput,
) -> laravel::Result<()> {
    fundraiser(cost_center).await?;
    if d.in_kind_cents < 0 || matches!((d.from, d.to), (Some(a), Some(b)) if a > b) {
        return Err(ledger::invalid("valore dei beni e durata").into());
    }
    let sides: HashMap<(String, Uuid), bool> =
        fundraising_entries(locale, legal_entity, cost_center)
            .await?
            .into_iter()
            .map(|e| {
                let side = incoming(&e.source, e.amount_cents);
                ((e.source, e.source_id), side)
            })
            .collect();
    for i in &d.items {
        let known = FUNDRAISING_LINES
            .iter()
            .any(|(c, _)| *c == i.line && *c != IN_KIND);
        let side = sides.get(&(i.source.clone(), i.source_id));
        if !known || side != Some(&i.line.starts_with('a')) {
            return Err(ledger::invalid("voce di un movimento").into());
        }
    }
    data::save(fundraising_key(legal_entity, cost_center), &json!(d)).await
}

pub(crate) async fn fundraising(
    locale: &str,
    legal_entity: Uuid,
    cost_center: Uuid,
) -> laravel::Result<FundraisingStatement> {
    let center = fundraiser(cost_center).await?;
    let d: FundraisingInput = match data::load(fundraising_key(legal_entity, cost_center)).await? {
        Some(v) => parse(v)?,
        None => FundraisingInput::default(),
    };
    let rows = fundraising_entries(locale, legal_entity, cost_center).await?;
    let received = |kind: Option<&str>| -> i64 {
        rows.iter()
            .filter(|e| incoming(&e.source, e.amount_cents) && e.account_kind.as_deref() == kind)
            .map(|e| e.amount_cents)
            .sum()
    };
    let (cash_in_cents, bank_in_cents, other_in_cents) = (
        received(Some("cash")),
        received(Some("bank")),
        received(None),
    );
    let movements: Vec<FundraisingMovement> = rows
        .into_iter()
        .map(|e| {
            let chosen = d
                .items
                .iter()
                .find(|i| i.source == e.source && i.source_id == e.source_id);
            FundraisingMovement {
                line: chosen.map_or_else(|| proposed(&e).to_owned(), |i| i.line.clone()),
                proposed: chosen.is_none(),
                source: e.source,
                source_id: e.source_id,
                day: e.day,
                counterpart: e.counterpart,
                description: e.description,
                amount_cents: e.amount_cents,
            }
        })
        .collect();
    let lines: Vec<FundLine> = FUNDRAISING_LINES
        .iter()
        .map(|(code, label)| {
            let sum: i64 = movements
                .iter()
                .filter(|m| m.line == *code)
                .map(|m| m.amount_cents)
                .sum();
            FundLine {
                code,
                label,
                cents: match *code {
                    IN_KIND => d.in_kind_cents,
                    c if c.starts_with('b') => -sum,
                    _ => sum,
                },
            }
        })
        .collect();
    let side = |prefix: char| -> i64 {
        lines
            .iter()
            .filter(|l| l.code.starts_with(prefix))
            .map(|l| l.cents)
            .sum()
    };
    let (in_cents, out_cents) = (side('a'), side('b'));
    Ok(FundraisingStatement {
        legal_entity_id: legal_entity,
        cost_center_id: cost_center,
        name: center.name.clone(),
        occasion: d.occasion.clone(),
        event_name: d.event_name.clone(),
        from: d.from.map(to_naive),
        to: d.to.map(to_naive),
        in_kind_cents: d.in_kind_cents,
        report: d.report.clone(),
        purpose: d.purpose.clone(),
        lines,
        in_cents,
        out_cents,
        result_cents: in_cents - out_cents,
        cash_in_cents,
        bank_in_cents,
        other_in_cents,
        movements,
    })
}

pub(crate) fn fundraising_table(s: &FundraisingStatement) -> Table {
    let mut rows: Vec<Vec<Cell>> = vec![];
    let mut push = |side: &str, label: &str, cents: i64| {
        rows.push(vec![
            Cell::Text(side.into()),
            Cell::Text(label.into()),
            Cell::Money(cents),
        ]);
    };
    for (prefix, side, total) in [
        ('a', "a) Proventi/entrate", s.in_cents),
        ('b', "b) Oneri/uscite", s.out_cents),
    ] {
        for l in s.lines.iter().filter(|l| l.code.starts_with(prefix)) {
            push(side, l.label, l.cents);
        }
        push(side, "Totale", total);
    }
    push("", "Risultato della singola raccolta (a-b)", s.result_cents);
    Table {
        name: "rendiconto-raccolta-fondi".into(),
        headers: vec!["Parte".into(), "Voce".into(), "Importo".into()],
        rows,
        archival: false,
    }
}

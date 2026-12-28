//! Fatture elettroniche (analisi M7). Si emettono a un'organizzazione (azienda, ente), numerate
//! senza buchi per entità e anno, con righe e IVA; il documento conserva i dati di chi emette e di
//! chi riceve e diventa l'XML FatturaPA tra privati (FPR12), da scaricare. L'invio automatico allo
//! SdI tramite un intermediario non c'è (decisione del 3/11/2026): l'XML si carica a mano.
//! Una fattura emessa non cambia: si storna con una nota di credito elettronica (TD04) nel suo
//! sezionale (`NC2026/0001`), collegata alla fattura, per intero, per righe o per importo.
//! [S] tracciato, regime fiscale e nature IVA da far rivedere a un commercialista.

use crate::sql::Fetch as _;
use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use serde_json::{Value, json};
use uuid::Uuid;

use laravel::model::create;

use crate::error::AppError;
use crate::models;
use crate::support::money::{percent_of, round_cents};
use crate::support::time::{from_naive, to_naive};
use laravel::numeric::Decimal;

/// Il sezionale delle note di credito elettroniche (TD04), distinto da quello delle note di
/// credito delle ricevute.
pub const CREDIT_NOTE_SERIES: &str = "fe";

/// Nature IVA delle operazioni senza imposta (tracciato 1.2.x).
const NATURES: &[&str] = &[
    "N1", "N2.1", "N2.2", "N3.1", "N3.2", "N3.3", "N3.4", "N3.5", "N3.6", "N4", "N5", "N6.9", "N7",
];

#[laravel::input]
#[derive(Serialize, Clone, utoipa::ToSchema)]
pub struct InvoiceLine {
    pub description: String,
    #[serde(default = "one")]
    pub quantity: i64,
    pub unit_cents: i64,
    /// Aliquota IVA in percentuale (22, 10, 5, 4); 0 vuole la natura.
    #[serde(serialize_with = "crate::support::money::as_number")]
    #[schema(value_type = f64)]
    pub vat_rate: Decimal,
    /// Natura dell'operazione senza IVA (es. `N4` esente, `N2.2` non soggetta).
    #[serde(default)]
    pub vat_nature: Option<String>,
}

fn one() -> i64 {
    1
}

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct InvoiceInput {
    pub legal_entity_id: Uuid,
    /// Il destinatario, persona o organizzazione.
    #[serde(default)]
    pub party_id: Option<Uuid>,
    /// Predefinita oggi.
    #[serde(default)]
    #[schema(value_type = Option<NaiveDate>)]
    pub issued_on: Option<laravel::time::civil::Date>,
    pub lines: Vec<InvoiceLine>,
    /// Regime fiscale di chi emette (predefinito `RF01`, ordinario).
    #[serde(default)]
    pub tax_regime: Option<String>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Invoice {
    pub id: Uuid,
    /// `invoice` o `credit_note` (nota di credito elettronica, TD04, numero con `NC`).
    pub kind: String,
    pub number: String,
    pub issued_on: NaiveDate,
    /// Sempre positivo, anche per una nota di credito.
    pub total_cents: i64,
}

/// Indirizzo in una riga ("Via Roma 1, 37060 Sona (VR)") diviso come lo vuole il tracciato:
/// (indirizzo, CAP, comune, provincia).
pub fn split_address(address: &str) -> Option<(String, String, String, Option<String>)> {
    let words: Vec<&str> = address.split_whitespace().collect();
    let cap_at = words.iter().rposition(|w| {
        let w = w.trim_matches(',');
        w.len() == 5 && w.chars().all(|c| c.is_ascii_digit())
    })?;
    let street = words[..cap_at]
        .join(" ")
        .trim_end_matches(',')
        .trim()
        .to_owned();
    let rest = words[cap_at + 1..].join(" ");
    let (city, province) = match rest.rsplit_once('(') {
        Some((city, p)) => {
            let p = p.trim_end_matches(')').trim().to_uppercase();
            (city.trim().to_owned(), (p.len() == 2).then_some(p))
        }
        None => (rest.trim().to_owned(), None),
    };
    (!street.is_empty() && !city.is_empty()).then(|| {
        (
            street,
            words[cap_at].trim_matches(',').to_owned(),
            city,
            province,
        )
    })
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Un'aliquota con due decimali, come la vuole il tracciato (`22.00`).
fn two_decimals(rate: &Decimal) -> String {
    let cents = round_cents(&(rate * Decimal::from(100)));
    euros(cents)
}

fn euros(cents: i64) -> String {
    format!(
        "{}{}.{:02}",
        if cents < 0 { "-" } else { "" },
        cents.abs() / 100,
        cents.abs() % 100
    )
}

/// Imponibile e imposta per aliquota e natura: le righe del riepilogo.
pub(crate) fn summary(lines: &[InvoiceLine]) -> Vec<(Decimal, Option<String>, i64, i64)> {
    let mut out: Vec<(Decimal, Option<String>, i64, i64)> = vec![];
    for l in lines {
        let taxable = l.quantity * l.unit_cents;
        match out
            .iter_mut()
            .find(|s| s.0 == l.vat_rate && s.1 == l.vat_nature)
        {
            Some(s) => s.2 += taxable,
            None => out.push((l.vat_rate.clone(), l.vat_nature.clone(), taxable, 0)),
        }
    }
    for s in &mut out {
        s.3 = percent_of(s.2, &s.0);
    }
    out
}

fn sede(address: &str) -> Result<String, String> {
    let (street, cap, city, province) = split_address(address).ok_or_else(|| {
        format!("indirizzo \"{address}\": serve \"Via e numero, CAP Comune (PR)\"")
    })?;
    Ok(format!(
        "<Sede><Indirizzo>{}</Indirizzo><CAP>{cap}</CAP><Comune>{}</Comune>{}<Nazione>IT</Nazione></Sede>",
        xml_escape(&street),
        xml_escape(&city),
        province.map_or(String::new(), |p| format!("<Provincia>{p}</Provincia>"))
    ))
}

/// L'XML FatturaPA (FPR12) dai dati conservati nel documento: fattura (TD01) o nota di credito (TD04).
pub fn fattura_pa(data: &Value) -> Result<String, String> {
    let issuer = &data["issuer"];
    let recipient = &data["recipient"];
    // una nota di credito elettronica (TD04) porta la fattura che storna
    let note = &data["credit_note"];
    let text = |v: &Value| xml_escape(v.as_str().unwrap_or_default());
    let lines: Vec<InvoiceLine> =
        serde_json::from_value(data["lines"].clone()).map_err(|e| e.to_string())?;
    let mut body = String::new();
    for (i, l) in lines.iter().enumerate() {
        body.push_str(&format!(
            "<DettaglioLinee><NumeroLinea>{}</NumeroLinea><Descrizione>{}</Descrizione><Quantita>{}.00</Quantita>\
             <PrezzoUnitario>{}</PrezzoUnitario><PrezzoTotale>{}</PrezzoTotale><AliquotaIVA>{}</AliquotaIVA>{}</DettaglioLinee>",
            i + 1,
            xml_escape(&l.description),
            l.quantity,
            euros(l.unit_cents),
            euros(l.quantity * l.unit_cents),
            two_decimals(&l.vat_rate),
            l.vat_nature.as_ref().map_or(String::new(), |n| format!("<Natura>{n}</Natura>"))
        ));
    }
    for (rate, nature, taxable, tax) in summary(&lines) {
        body.push_str(&format!(
            "<DatiRiepilogo><AliquotaIVA>{}</AliquotaIVA>{}<ImponibileImporto>{}</ImponibileImporto>\
             <Imposta>{}</Imposta>{}</DatiRiepilogo>",
            two_decimals(&rate),
            nature.as_ref().map_or(String::new(), |n| format!("<Natura>{n}</Natura>")),
            euros(taxable),
            euros(tax),
            if nature.is_some() { "" } else { "<EsigibilitaIVA>I</EsigibilitaIVA>" }
        ));
    }
    let recipient_ids = format!(
        "{}{}",
        recipient["vat_number"]
            .as_str()
            .map_or(String::new(), |v| format!(
                "<IdFiscaleIVA><IdPaese>IT</IdPaese><IdCodice>{}</IdCodice></IdFiscaleIVA>",
                xml_escape(v)
            )),
        recipient["tax_code"]
            .as_str()
            .map_or(String::new(), |c| format!(
                "<CodiceFiscale>{}</CodiceFiscale>",
                xml_escape(c)
            ))
    );
    let sdi = xml_escape(recipient["sdi_code"].as_str().unwrap_or("0000000"));
    let pec = match (sdi.as_str(), recipient["pec"].as_str()) {
        ("0000000", Some(pec)) => format!("<PECDestinatario>{}</PECDestinatario>", xml_escape(pec)),
        _ => String::new(),
    };
    let stamp = data["stamp_duty"]
        .as_object()
        .filter(|s| s.get("amount").and_then(Value::as_i64).unwrap_or(0) > 0)
        .map_or(String::new(), |s| {
            format!(
                "<DatiBollo>{}<ImportoBollo>{}</ImportoBollo></DatiBollo>",
                if s.get("mode").and_then(Value::as_str) == Some("virtual") {
                    "<BolloVirtuale>SI</BolloVirtuale>"
                } else {
                    ""
                },
                euros(s.get("amount").and_then(Value::as_i64).unwrap_or(0))
            )
        });
    Ok(format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<p:FatturaElettronica versione="FPR12" xmlns:p="http://ivaservizi.agenziaentrate.gov.it/docs/xsd/fatture/v1.2" xmlns:ds="http://www.w3.org/2000/09/xmldsig#" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><FatturaElettronicaHeader><DatiTrasmissione><IdTrasmittente><IdPaese>IT</IdPaese><IdCodice>{issuer_cf}</IdCodice></IdTrasmittente><ProgressivoInvio>{progressive}</ProgressivoInvio><FormatoTrasmissione>FPR12</FormatoTrasmissione><CodiceDestinatario>{sdi}</CodiceDestinatario>{pec}</DatiTrasmissione><CedentePrestatore><DatiAnagrafici><IdFiscaleIVA><IdPaese>IT</IdPaese><IdCodice>{issuer_vat}</IdCodice></IdFiscaleIVA><CodiceFiscale>{issuer_cf}</CodiceFiscale><Anagrafica><Denominazione>{issuer_name}</Denominazione></Anagrafica><RegimeFiscale>{regime}</RegimeFiscale></DatiAnagrafici>{issuer_sede}</CedentePrestatore><CessionarioCommittente><DatiAnagrafici>{recipient_ids}<Anagrafica>{recipient_name}</Anagrafica></DatiAnagrafici>{recipient_sede}</CessionarioCommittente></FatturaElettronicaHeader><FatturaElettronicaBody><DatiGenerali><DatiGeneraliDocumento><TipoDocumento>{kind}</TipoDocumento><Divisa>EUR</Divisa><Data>{date}</Data><Numero>{number}</Numero>{stamp}<ImportoTotaleDocumento>{total}</ImportoTotaleDocumento>{causale}</DatiGeneraliDocumento>{linked}</DatiGenerali><DatiBeniServizi>{body}</DatiBeniServizi></FatturaElettronicaBody></p:FatturaElettronica>
"#,
        issuer_cf = text(&issuer["tax_code"]),
        issuer_vat = text(&issuer["vat_number"]),
        issuer_name = text(&issuer["name"]),
        issuer_sede = sede(issuer["address"].as_str().unwrap_or_default())?,
        regime = text(&data["invoice"]["tax_regime"]),
        progressive = text(&data["invoice"]["progressive"]),
        // una persona fisica ha nome e cognome al posto della denominazione
        recipient_name = match (
            recipient["first_name"].as_str(),
            recipient["last_name"].as_str()
        ) {
            (Some(first), Some(last)) => format!(
                "<Nome>{}</Nome><Cognome>{}</Cognome>",
                xml_escape(first),
                xml_escape(last)
            ),
            _ => format!(
                "<Denominazione>{}</Denominazione>",
                text(&recipient["name"])
            ),
        },
        recipient_sede = sede(recipient["address"].as_str().unwrap_or_default())?,
        date = text(&data["invoice"]["date"]),
        number = text(&data["invoice"]["number"]),
        total = euros(data["invoice"]["total"].as_i64().unwrap_or(0)),
        kind = if note.is_null() { "TD01" } else { "TD04" },
        causale = note["reason"].as_str().map_or(String::new(), |r| format!(
            "<Causale>{}</Causale>",
            xml_escape(&r.chars().take(200).collect::<String>())
        )),
        linked = if note.is_null() {
            String::new()
        } else {
            format!(
                "<DatiFattureCollegate><IdDocumento>{}</IdDocumento><Data>{}</Data></DatiFattureCollegate>",
                text(&note["invoice_number"]),
                text(&note["invoice_date"])
            )
        },
    ))
}

/// Modello interno della fattura, della sua bozza e della nota di credito elettronica.
pub const INVOICE_HTML: &str = include_str!("../../templates/invoice.html");

/// I dati del documento con `print` per il modello: titolo, numero, righe con l'importo e i totali.
pub(crate) fn printable(mut data: Value) -> Value {
    let lines: Vec<InvoiceLine> = serde_json::from_value(data["lines"].clone()).unwrap_or_default();
    let taxable: i64 = lines.iter().map(|l| l.quantity * l.unit_cents).sum();
    let total = total(&lines);
    let rows: Vec<Value> = lines
        .iter()
        .map(|l| {
            json!({"description": l.description, "quantity": l.quantity, "unit": l.unit_cents,
                   "amount": l.quantity * l.unit_cents,
                   "vat": l.vat_nature.clone().unwrap_or_else(|| format!("{}%", l.vat_rate.to_f64().unwrap_or_default()))})
        })
        .collect();
    // la carta intestata vuole `org`: qui basta la copia di chi emette
    if data["org"].is_null() {
        let i = &data["issuer"];
        data["org"] = json!({"name": i["name"], "tax_code": i["tax_code"], "vat_number": i["vat_number"],
                             "address": i["address"], "primary_color": "#1f1d1a", "secondary_color": "#6b655c",
                             "registrations": []});
    }
    let note = &data["credit_note"];
    data["print"] = json!({
        "title": if note.is_null() { "Fattura" } else { "Nota di credito" },
        "draft": data["invoice"]["number"].is_null(),
        "number": data["invoice"]["number"], "date": data["invoice"]["date"],
        "related": if note.is_null() { Value::Null } else { json!({"number": note["invoice_number"], "date": note["invoice_date"]}) },
        "reason": note["reason"],
        "lines": rows, "taxable": taxable, "vat": total - taxable, "total": total,
    });
    data
}

/// La pagina di una fattura, di una bozza o di una nota di credito elettronica, dai suoi dati.
pub(crate) async fn page(data: Value) -> Result<crate::pdf::Page, AppError> {
    let page = crate::layouts::Layout {
        code: "",
        html: INVOICE_HTML,
        paper: Some("a4"),
        parent: None,
    };
    let (html, paper) = crate::layouts::compose(page, &printable(data), None).await?;
    Ok(crate::pdf::Page {
        html,
        paper,
        pdfa: false,
    })
}

/// La pagina di una fattura in bozza, con la scritta «Bozza» e senza numero.
pub(crate) async fn draft_page(id: Uuid) -> Result<crate::pdf::Page, AppError> {
    let draft = crate::actions::data::invoice_drafts::find(id).await?;
    let (issuer, recipient, _) = copies(draft.legal_entity_id, Some(draft.party_id)).await?;
    page(json!({"issuer": issuer, "recipient": recipient, "lines": draft.lines, "invoice": {}}))
        .await
}

/// Righe valide: descrizione, quantità e prezzo; aliquota o, a zero, la natura.
pub(crate) fn check_lines(lines: &[InvoiceLine]) -> Result<(), AppError> {
    let zero = Decimal::from(0);
    let lines_ok = !lines.is_empty()
        && lines.iter().all(|l| {
            !l.description.trim().is_empty()
                && (1..=100_000).contains(&l.quantity)
                && (1..=1_000_000_000).contains(&l.unit_cents)
                && l.vat_rate >= zero
                && l.vat_rate <= Decimal::from(100)
                && match &l.vat_nature {
                    Some(n) => l.vat_rate == zero && NATURES.contains(&n.as_str()),
                    None => l.vat_rate > zero,
                }
        });
    if !lines_ok {
        return Err(AppError::InvoiceInvalid(
            "righe: descrizione, quantità e prezzo; aliquota o, a zero, la natura".into(),
        ));
    }
    Ok(())
}

/// Totale con l'IVA, in centesimi.
pub(crate) fn total(lines: &[InvoiceLine]) -> i64 {
    summary(lines).iter().map(|s| s.2 + s.3).sum()
}

/// Emette la fattura nella transazione di chi chiama (che controlla il permesso): numero, copie
/// dei dati, bollo, XML valido.
pub(crate) async fn create(i: InvoiceInput) -> Result<Invoice, AppError> {
    issue(None, i).await
}

/// Come `create`, con l'id dato: la fattura emessa da una bozza ne tiene l'id.
pub(crate) async fn issue(id: Option<Uuid>, i: InvoiceInput) -> Result<Invoice, AppError> {
    let invalid = |d: &str| AppError::InvoiceInvalid(d.into());
    check_lines(&i.lines)?;
    let regime = i.tax_regime.unwrap_or_else(|| "RF01".into());
    if !(regime.len() == 4 && regime.starts_with("RF")) {
        return Err(invalid("regime fiscale"));
    }
    let (issuer, recipient, recipient_party_id) = copies(i.legal_entity_id, i.party_id).await?;
    if issuer["vat_number"].is_null() {
        return Err(invalid("l'entità non ha la partita IVA"));
    }
    if recipient["vat_number"].is_null() && recipient["tax_code"].is_null() {
        return Err(invalid(
            "il destinatario non ha partita IVA né codice fiscale",
        ));
    }
    let today = crate::tenancy::today().await?;
    let issued_on = i.issued_on.map(to_naive).unwrap_or(today);
    let year = issued_on.year() as i16;
    // SQL: il prefisso dell'entità è la serie; il lucchetto mette in fila le emissioni anche quando
    // il prefisso cambia
    let series: String = crate::sql::query(
        "select invoice_prefix from legal_entity where id = $1 for no key update",
    )
    .bind(i.legal_entity_id)
    .scalar_one()
    .await?;
    // SQL: il numero successivo della serie da `next_document_number`, un upsert atomico; preso
    // prima del controllo sulla data, così la riga della serie fa da lucchetto e due emissioni
    // insieme non danno numeri fuori dall'ordine delle date (un errore annulla tutto)
    let number: i32 = crate::sql::query("select next_document_number($1, 'invoice', $2, $3)")
        .bind(i.legal_entity_id)
        .bind(&series)
        .bind(year)
        .scalar_one()
        .await?;
    // la numerazione di una serie segue le date: niente date future né prima della sua ultima fattura
    let last: Option<NaiveDate> = models::FiscalDocument::query()
        .filter(models::FiscalDocument::legal_entity_id.eq(i.legal_entity_id))
        .filter(models::FiscalDocument::kind.eq("invoice"))
        .filter(models::FiscalDocument::series.eq(series.as_str()))
        .filter(models::FiscalDocument::year.eq(year))
        .max::<laravel::time::civil::Date>(models::FiscalDocument::issued_on)
        .await?
        .map(to_naive);
    if issued_on > today || last.is_some_and(|l| issued_on < l) {
        return Err(invalid(
            "data della fattura: non nel futuro né prima dell'ultima fattura emessa",
        ));
    }
    let shown = crate::actions::fiscal::label(&series, year, number);
    let progressive = progressive(i.legal_entity_id, &series, year, number).await?;
    let total = total(&i.lines);
    // bollo sulle operazioni senza IVA, con la regola dell'entità
    let untaxed: i64 = i
        .lines
        .iter()
        .filter(|l| l.vat_nature.is_some())
        .map(|l| l.quantity * l.unit_cents)
        .sum();
    let stamp = crate::actions::receipts::stamp_duty(i.legal_entity_id, untaxed).await?;
    let data = json!({
        "issuer": issuer,
        "recipient": recipient,
        "lines": i.lines,
        "stamp_duty": stamp,
        "invoice": {"number": shown, "date": issued_on.to_string(), "total": total, "tax_regime": regime,
                    "progressive": progressive},
    });
    // si emette solo ciò che diventa un XML valido
    fattura_pa(&data).map_err(AppError::InvoiceInvalid)?;
    let id = match id {
        Some(id) => id,
        // SQL: lo stesso default della colonna
        None => crate::sql::query("select uuidv7()").scalar_one().await?,
    };
    create!(models::FiscalDocument {
        id,
        legal_entity_id: i.legal_entity_id,
        kind: "invoice",
        series: &series,
        year,
        number,
        issued_on: from_naive(issued_on),
        issuer: &data["issuer"],
        recipient: &data["recipient"],
        recipient_party_id,
        lines: &data["lines"],
        total_cents: total,
        data: &data,
    })
    .await?;
    Ok(Invoice {
        id,
        kind: "invoice".to_owned(),
        number: shown,
        issued_on,
        total_cents: total,
    })
}

/// Una bozza che non c'è: 409 se nel frattempo è diventata una fattura, altrimenti 404.
pub(crate) async fn missing_draft(id: Uuid) -> AppError {
    let issued = models::FiscalDocument::query()
        .filter(models::FiscalDocument::id.eq(id))
        .exists()
        .await;
    match issued {
        Ok(true) => AppError::InvoiceIssued,
        Ok(false) => AppError::NotFound,
        Err(e) => e.into(),
    }
}

/// Emette la bozza con la data di oggi e il numero successivo: diventa la fattura (stesso id).
pub(crate) async fn issue_draft(id: Uuid) -> Result<Invoice, AppError> {
    // il lucchetto sulla bozza: due clic non fanno due fatture
    let Some(draft) = models::InvoiceDraft::query()
        .filter(models::InvoiceDraft::id.eq(id))
        .lock_for_update()
        .first()
        .await?
    else {
        return Err(missing_draft(id).await);
    };
    let lines: Vec<InvoiceLine> = serde_json::from_value(draft.lines.clone())
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let invoice = issue(
        Some(id),
        InvoiceInput {
            legal_entity_id: draft.legal_entity_id,
            party_id: draft.person_id.or(draft.organization_id),
            issued_on: None,
            lines,
            tax_regime: draft.tax_regime.clone(),
        },
    )
    .await?;
    draft.delete().await?;
    Ok(invoice)
}

/// Il progressivo d'invio dell'XML, che non si ripete fra le serie dell'entità: il numero, o con un
/// prefisso il conto delle fatture dell'anno in tutte le serie con prefisso, dopo una «F».
async fn progressive(
    entity: Uuid,
    series: &str,
    year: i16,
    number: i32,
) -> Result<String, AppError> {
    let yy = year % 100;
    if series.is_empty() {
        return Ok(format!("{yy:02}{number:05}"));
    }
    let before = models::FiscalDocument::query()
        .filter(models::FiscalDocument::legal_entity_id.eq(entity))
        .filter(models::FiscalDocument::kind.eq("invoice"))
        .filter(models::FiscalDocument::series.ne(""))
        .filter(models::FiscalDocument::year.eq(year))
        .count()
        .await?;
    Ok(format!("F{yy:02}{:05}", before + 1))
}

/// Quanto resta da stornare di una fattura: il totale meno le sue note di credito (negative).
pub(crate) async fn left_to_credit(invoice: Uuid, total: i64) -> Result<i64, AppError> {
    let credited = -laravel::db::table("fiscal_document")
        .filter(
            laravel::db::col("related_document_id").eq(invoice)
                & laravel::db::col("kind").eq("credit_note"),
        )
        .sum::<i64>("total_cents")
        .await?
        .unwrap_or(0);
    Ok(total - credited)
}

/// Le righe di uno storno parziale per importo (IVA compresa): una sola, con l'aliquota della
/// fattura, che deve essere una.
fn partial_line(
    invoice_lines: &[InvoiceLine],
    number: &str,
    amount: i64,
) -> Result<Vec<InvoiceLine>, AppError> {
    let invalid = |d: &str| AppError::InvoiceInvalid(d.into());
    let first = invoice_lines
        .first()
        .ok_or_else(|| invalid("fattura senza righe"))?;
    if invoice_lines
        .iter()
        .any(|l| l.vat_rate != first.vat_rate || l.vat_nature != first.vat_nature)
    {
        return Err(invalid(
            "fattura con più aliquote: indica le righe da stornare",
        ));
    }
    // l'imponibile che, con l'IVA arrotondata, dà proprio l'importo
    let guess = round_cents(
        &(Decimal::from(amount) * Decimal::from(100) / (Decimal::from(100) + &first.vat_rate)),
    );
    let line = |unit_cents| InvoiceLine {
        description: format!("Storno parziale della fattura n. {number}"),
        quantity: 1,
        unit_cents,
        vat_rate: first.vat_rate.clone(),
        vat_nature: first.vat_nature.clone(),
    };
    (guess - 1..=guess + 1)
        .map(|unit| vec![line(unit)])
        .find(|lines| total(lines) == amount && lines[0].unit_cents > 0)
        .ok_or_else(|| invalid("importo dello storno: con questa aliquota non torna al centesimo"))
}

/// Nota di credito elettronica (TD04) di una fattura emessa: tutta (le righe della fattura), per
/// righe o per importo, mai oltre quanto resta da stornare. Numerata nel suo sezionale, con la data
/// di oggi, collegata alla fattura nell'XML (`DatiFattureCollegate`). Nella transazione di chi
/// chiama, che controlla il permesso.
pub(crate) async fn credit_note(
    invoice_id: Uuid,
    amount: Option<i64>,
    lines: Option<Vec<InvoiceLine>>,
    reason: &str,
) -> Result<crate::actions::fiscal::CreditNote, AppError> {
    let invalid = |d: &str| AppError::InvoiceInvalid(d.into());
    let reason = reason.trim();
    if reason.is_empty() || reason.chars().count() > 200 {
        return Err(invalid("motivo dello storno, al più 200 caratteri"));
    }
    let invoice = models::FiscalDocument::query()
        .filter(models::FiscalDocument::id.eq(invoice_id))
        .filter(models::FiscalDocument::kind.eq("invoice"))
        .lock_for_update()
        .first()
        .await?
        .ok_or(AppError::NotFound)?;
    let data = invoice.data.unwrap_or_default();
    let invoice_lines: Vec<InvoiceLine> = serde_json::from_value(data["lines"].clone())
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let invoice_number =
        crate::actions::fiscal::label(&invoice.series, invoice.year, invoice.number);
    let left = left_to_credit(invoice_id, invoice.total_cents).await?;
    if left <= 0 {
        return Err(invalid("la fattura è già stornata del tutto"));
    }
    let lines = match (lines, amount) {
        (Some(_), Some(_)) => return Err(invalid("righe o importo, non entrambi")),
        (Some(lines), None) => {
            check_lines(&lines)?;
            lines
        }
        (None, Some(amount)) if amount <= 0 => return Err(invalid("importo dello storno")),
        // tutto quanto, e nulla è ancora stornato: le righe della fattura
        (None, Some(amount)) if amount == left && left == invoice.total_cents => invoice_lines,
        (None, None) if left == invoice.total_cents => invoice_lines,
        (None, amount) => partial_line(&invoice_lines, &invoice_number, amount.unwrap_or(left))?,
    };
    let note_total = total(&lines);
    if note_total > left {
        return Err(invalid("lo storno supera quanto resta della fattura"));
    }
    let today = crate::tenancy::today().await?;
    let year = today.year() as i16;
    // SQL: il numero successivo del sezionale da `next_document_number`, un upsert atomico
    let number: i32 = crate::sql::query("select next_document_number($1, 'credit_note', $2, $3)")
        .bind(invoice.legal_entity_id)
        .bind(CREDIT_NOTE_SERIES)
        .bind(year)
        .scalar_one()
        .await?;
    let shown = format!(
        "NC{}",
        crate::actions::fiscal::label(CREDIT_NOTE_SERIES, year, number)
    );
    let note = json!({
        "issuer": data["issuer"],
        "recipient": data["recipient"],
        "lines": lines,
        "invoice": {"number": shown, "date": today.to_string(), "total": note_total,
                    "tax_regime": data["invoice"]["tax_regime"],
                    "progressive": format!("N{:02}{number:05}", year % 100)},
        "credit_note": {"invoice_number": invoice_number, "invoice_date": data["invoice"]["date"],
                        "reason": reason},
    });
    fattura_pa(&note).map_err(AppError::InvoiceInvalid)?;
    let id = create!(models::FiscalDocument {
        legal_entity_id: invoice.legal_entity_id,
        kind: "credit_note",
        series: CREDIT_NOTE_SERIES,
        year,
        number,
        issued_on: from_naive(today),
        related_document_id: invoice_id,
        issuer: &note["issuer"],
        recipient: &note["recipient"],
        recipient_party_id: invoice.recipient_party_id,
        lines: &note["lines"],
        // come le note di credito delle ricevute: il totale è negativo
        total_cents: -note_total,
        data: &note,
    })
    .await?
    .id;
    Ok(crate::actions::fiscal::CreditNote { id, number: shown })
}

/// Le copie di chi emette e di chi riceve, come le conserva la fattura, e il soggetto destinatario.
pub(crate) async fn copies(
    legal_entity_id: Uuid,
    party_id: Option<Uuid>,
) -> Result<(Value, Value, Option<Uuid>), AppError> {
    let invalid = |d: &str| AppError::InvoiceInvalid(d.into());
    // SQL: le copie di emittente e destinatario come oggetti jsonb (`jsonb_build_object`, `nullif`)
    let issuer: Value = crate::sql::query(
        "select jsonb_build_object('name', name, 'tax_code', tax_code, 'vat_number', vat_number, 'address', address)
         from legal_entity where id = $1",
    )
    .bind(legal_entity_id).scalar_optional()
    .await?
    .ok_or(AppError::NotFound)?;
    let party = crate::actions::parties::pair(party_id).await?;
    let recipient: Value = match party {
        // SQL: come sopra
        crate::actions::parties::Pair { organization_id: Some(o), .. } => crate::sql::query(
            "select jsonb_build_object('name', name, 'tax_code', nullif(tax_code, ''), 'vat_number', nullif(vat_number, ''),
                                       'sdi_code', nullif(upper(sdi_code), ''), 'pec', nullif(pec, ''), 'address', address)
             from organization where id = $1",
        )
        .bind(o),
        // un privato: niente partita IVA né codice destinatario, indirizzo in una riga come per le organizzazioni
        // SQL: come sopra, con l'indirizzo composto dalle sue parti
        crate::actions::parties::Pair { person_id: Some(p), .. } => crate::sql::query(
            "select jsonb_build_object('name', last_name || ' ' || first_name, 'first_name', first_name,
                                       'last_name', last_name, 'tax_code', nullif(tax_code, ''),
                                       'address', street || ', ' || postal_code || ' ' || city
                                                  || coalesce(' (' || nullif(province, '') || ')', ''))
             from person where id = $1 and deleted_at is null",
        )
        .bind(p),
        _ => return Err(invalid("manca il destinatario")),
    }
    .scalar_optional()
    .await?
    .ok_or(AppError::NotFound)?;
    let recipient_party_id = party.person_id.or(party.organization_id);
    Ok((issuer, recipient, recipient_party_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indirizzo_diviso() {
        assert_eq!(
            split_address("Via Roma 1, 37060 Sona (vr)"),
            Some((
                "Via Roma 1".into(),
                "37060".into(),
                "Sona".into(),
                Some("VR".into())
            ))
        );
        assert_eq!(
            split_address("Piazza Bra 10 37121 Verona"),
            Some((
                "Piazza Bra 10".into(),
                "37121".into(),
                "Verona".into(),
                None
            ))
        );
        assert_eq!(split_address("Via Roma 1, Sona"), None);
    }

    #[test]
    fn riepilogo_per_aliquota() {
        let line = |cents: i64, rate: i64, nature: Option<&str>| InvoiceLine {
            description: "x".into(),
            quantity: 2,
            unit_cents: cents,
            vat_rate: Decimal::from(rate),
            vat_nature: nature.map(Into::into),
        };
        let s = summary(&[
            line(1000, 22, None),
            line(500, 22, None),
            line(4000, 0, Some("N4")),
        ]);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].2, s[0].3), (3000, 660));
        assert_eq!((s[1].2, s[1].3), (8000, 0));
    }
}

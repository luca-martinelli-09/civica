//! Fatture elettroniche (analisi M7). Si emettono a un'organizzazione (azienda, ente), numerate
//! senza buchi per entità e anno, con righe e IVA; il documento conserva i dati di chi emette e di
//! chi riceve e diventa l'XML FatturaPA tra privati (FPR12), da scaricare. L'invio automatico allo
//! SdI tramite un intermediario non c'è (decisione del 3/11/2026): l'XML si carica a mano.
//! [S] tracciato, regime fiscale e nature IVA da far rivedere a un commercialista.

use crate::State;
use axum::Json;
use axum::extract::Path;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::AppState;
use crate::auth::CurrentAccount;
use crate::error::{AppError, ErrorBody};
use crate::permissions::{PAYMENT_RECORD, PERSON_READ};

/// Nature IVA delle operazioni senza imposta (tracciato 1.2.x).
const NATURES: &[&str] = &[
    "N1", "N2.1", "N2.2", "N3.1", "N3.2", "N3.3", "N3.4", "N3.5", "N3.6", "N4", "N5", "N6.9", "N7",
];

#[derive(Deserialize, Serialize, Clone, utoipa::ToSchema)]
pub struct InvoiceLine {
    pub description: String,
    #[serde(default = "one")]
    pub quantity: i64,
    pub unit_cents: i64,
    /// Aliquota IVA in percentuale (22, 10, 5, 4); 0 vuole la natura.
    pub vat_rate: f64,
    /// Natura dell'operazione senza IVA (es. `N4` esente, `N2.2` non soggetta).
    #[serde(default)]
    pub vat_nature: Option<String>,
}

fn one() -> i64 {
    1
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct InvoiceInput {
    pub legal_entity_id: Uuid,
    pub organization_id: Uuid,
    /// Predefinita oggi.
    #[serde(default)]
    pub issued_on: Option<NaiveDate>,
    pub lines: Vec<InvoiceLine>,
    /// Regime fiscale di chi emette (predefinito `RF01`, ordinario).
    #[serde(default)]
    pub tax_regime: Option<String>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Invoice {
    pub id: Uuid,
    pub number: String,
    pub issued_on: NaiveDate,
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

fn euros(cents: i64) -> String {
    format!(
        "{}{}.{:02}",
        if cents < 0 { "-" } else { "" },
        cents.abs() / 100,
        cents.abs() % 100
    )
}

/// Imponibile e imposta per aliquota e natura: le righe del riepilogo.
fn summary(lines: &[InvoiceLine]) -> Vec<(f64, Option<String>, i64, i64)> {
    let mut out: Vec<(f64, Option<String>, i64, i64)> = vec![];
    for l in lines {
        let taxable = l.quantity * l.unit_cents;
        match out
            .iter_mut()
            .find(|s| s.0 == l.vat_rate && s.1 == l.vat_nature)
        {
            Some(s) => s.2 += taxable,
            None => out.push((l.vat_rate, l.vat_nature.clone(), taxable, 0)),
        }
    }
    for s in &mut out {
        s.3 = (s.2 as f64 * s.0 / 100.0).round() as i64;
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

/// L'XML FatturaPA (FPR12) dai dati conservati nel documento.
pub fn fattura_pa(data: &Value) -> Result<String, String> {
    let issuer = &data["issuer"];
    let recipient = &data["recipient"];
    let text = |v: &Value| xml_escape(v.as_str().unwrap_or_default());
    let lines: Vec<InvoiceLine> =
        serde_json::from_value(data["lines"].clone()).map_err(|e| e.to_string())?;
    let mut body = String::new();
    for (i, l) in lines.iter().enumerate() {
        body.push_str(&format!(
            "<DettaglioLinee><NumeroLinea>{}</NumeroLinea><Descrizione>{}</Descrizione><Quantita>{}.00</Quantita>\
             <PrezzoUnitario>{}</PrezzoUnitario><PrezzoTotale>{}</PrezzoTotale><AliquotaIVA>{:.2}</AliquotaIVA>{}</DettaglioLinee>",
            i + 1,
            xml_escape(&l.description),
            l.quantity,
            euros(l.unit_cents),
            euros(l.quantity * l.unit_cents),
            l.vat_rate,
            l.vat_nature.as_ref().map_or(String::new(), |n| format!("<Natura>{n}</Natura>"))
        ));
    }
    for (rate, nature, taxable, tax) in summary(&lines) {
        body.push_str(&format!(
            "<DatiRiepilogo><AliquotaIVA>{rate:.2}</AliquotaIVA>{}<ImponibileImporto>{}</ImponibileImporto>\
             <Imposta>{}</Imposta>{}</DatiRiepilogo>",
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
                "<IdFiscaleIVA><IdPaese>IT</IdPaese><IdCodice>{v}</IdCodice></IdFiscaleIVA>"
            )),
        recipient["tax_code"]
            .as_str()
            .map_or(String::new(), |c| format!(
                "<CodiceFiscale>{c}</CodiceFiscale>"
            ))
    );
    let sdi = recipient["sdi_code"].as_str().unwrap_or("0000000");
    let pec = match (sdi, recipient["pec"].as_str()) {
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
<p:FatturaElettronica versione="FPR12" xmlns:p="http://ivaservizi.agenziaentrate.gov.it/docs/xsd/fatture/v1.2" xmlns:ds="http://www.w3.org/2000/09/xmldsig#" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><FatturaElettronicaHeader><DatiTrasmissione><IdTrasmittente><IdPaese>IT</IdPaese><IdCodice>{issuer_cf}</IdCodice></IdTrasmittente><ProgressivoInvio>{progressive}</ProgressivoInvio><FormatoTrasmissione>FPR12</FormatoTrasmissione><CodiceDestinatario>{sdi}</CodiceDestinatario>{pec}</DatiTrasmissione><CedentePrestatore><DatiAnagrafici><IdFiscaleIVA><IdPaese>IT</IdPaese><IdCodice>{issuer_vat}</IdCodice></IdFiscaleIVA><CodiceFiscale>{issuer_cf}</CodiceFiscale><Anagrafica><Denominazione>{issuer_name}</Denominazione></Anagrafica><RegimeFiscale>{regime}</RegimeFiscale></DatiAnagrafici>{issuer_sede}</CedentePrestatore><CessionarioCommittente><DatiAnagrafici>{recipient_ids}<Anagrafica><Denominazione>{recipient_name}</Denominazione></Anagrafica></DatiAnagrafici>{recipient_sede}</CessionarioCommittente></FatturaElettronicaHeader><FatturaElettronicaBody><DatiGenerali><DatiGeneraliDocumento><TipoDocumento>TD01</TipoDocumento><Divisa>EUR</Divisa><Data>{date}</Data><Numero>{number}</Numero>{stamp}<ImportoTotaleDocumento>{total}</ImportoTotaleDocumento></DatiGeneraliDocumento></DatiGenerali><DatiBeniServizi>{body}</DatiBeniServizi></FatturaElettronicaBody></p:FatturaElettronica>
"#,
        issuer_cf = text(&issuer["tax_code"]),
        issuer_vat = text(&issuer["vat_number"]),
        issuer_name = text(&issuer["name"]),
        issuer_sede = sede(issuer["address"].as_str().unwrap_or_default())?,
        regime = text(&data["invoice"]["tax_regime"]),
        progressive = text(&data["invoice"]["progressive"]),
        recipient_name = text(&recipient["name"]),
        recipient_sede = sede(recipient["address"].as_str().unwrap_or_default())?,
        date = text(&data["invoice"]["date"]),
        number = text(&data["invoice"]["number"]),
        total = euros(data["invoice"]["total"].as_i64().unwrap_or(0)),
    ))
}

/// Emette una fattura elettronica a un'organizzazione. Permesso `payment.record`.
#[utoipa::path(post, path = "/invoices", tag = "money", request_body = InvoiceInput, security(("session" = [])),
    responses((status = 201, body = Invoice), (status = 400, body = ErrorBody, description = "`invoice.invalid` (con `detail`)"),
              (status = 404, body = ErrorBody)))]
pub async fn issue(
    State(state): State<AppState>,
    current: CurrentAccount,
    Json(i): Json<InvoiceInput>,
) -> Result<(StatusCode, Json<Invoice>), AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PAYMENT_RECORD).await?;
    let invoice = create(&mut tx, i).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(invoice)))
}

/// Righe valide: descrizione, quantità e prezzo; aliquota o, a zero, la natura.
pub(crate) fn check_lines(lines: &[InvoiceLine]) -> Result<(), AppError> {
    let lines_ok = !lines.is_empty()
        && lines.iter().all(|l| {
            !l.description.trim().is_empty()
                && l.quantity > 0
                && l.unit_cents > 0
                && (0.0..=100.0).contains(&l.vat_rate)
                && match &l.vat_nature {
                    Some(n) => l.vat_rate == 0.0 && NATURES.contains(&n.as_str()),
                    None => l.vat_rate > 0.0,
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
pub(crate) async fn create(
    tx: &mut sqlx::PgConnection,
    i: InvoiceInput,
) -> Result<Invoice, AppError> {
    let invalid = |d: &str| AppError::InvoiceInvalid(d.into());
    check_lines(&i.lines)?;
    let regime = i.tax_regime.unwrap_or_else(|| "RF01".into());
    if !(regime.len() == 4 && regime.starts_with("RF")) {
        return Err(invalid("regime fiscale"));
    }
    let issuer: Value = sqlx::query_scalar(
        "select jsonb_build_object('name', name, 'tax_code', tax_code, 'vat_number', vat_number, 'address', address)
         from legal_entity where id = $1",
    )
    .bind(i.legal_entity_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    let recipient: Value = sqlx::query_scalar(
        "select jsonb_build_object('name', name, 'tax_code', nullif(tax_code, ''), 'vat_number', nullif(vat_number, ''),
                                   'sdi_code', nullif(upper(sdi_code), ''), 'pec', nullif(pec, ''), 'address', address)
         from organization where id = $1",
    )
    .bind(i.organization_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(AppError::NotFound)?;
    if issuer["vat_number"].is_null() {
        return Err(invalid("l'entità non ha la partita IVA"));
    }
    if recipient["vat_number"].is_null() && recipient["tax_code"].is_null() {
        return Err(invalid(
            "il destinatario non ha partita IVA né codice fiscale",
        ));
    }
    let today = crate::tenancy::today(&mut *tx).await?;
    let issued_on = i.issued_on.unwrap_or(today);
    let year = issued_on.year() as i16;
    // la numerazione delle fatture segue le date: niente date future né prima dell'ultima fattura
    let last: Option<NaiveDate> = sqlx::query_scalar(
        "select max(issued_on) from fiscal_document where legal_entity_id = $1 and kind = 'invoice' and year = $2",
    )
    .bind(i.legal_entity_id)
    .bind(year)
    .fetch_one(&mut *tx)
    .await?;
    if issued_on > today || last.is_some_and(|l| issued_on < l) {
        return Err(invalid(
            "data della fattura: non nel futuro né prima dell'ultima fattura emessa",
        ));
    }
    let number: i32 = sqlx::query_scalar("select next_document_number($1, 'invoice', '', $2)")
        .bind(i.legal_entity_id)
        .bind(year)
        .fetch_one(&mut *tx)
        .await?;
    let shown = format!("{year}/{number:04}");
    let total = total(&i.lines);
    // bollo sulle operazioni senza IVA, con la regola dell'entità
    let untaxed: i64 = i
        .lines
        .iter()
        .filter(|l| l.vat_nature.is_some())
        .map(|l| l.quantity * l.unit_cents)
        .sum();
    let stamp = crate::receipts::stamp_duty(&mut *tx, i.legal_entity_id, untaxed).await?;
    let data = json!({
        "issuer": issuer,
        "recipient": recipient,
        "lines": i.lines,
        "stamp_duty": stamp,
        "invoice": {"number": shown, "date": issued_on.to_string(), "total": total, "tax_regime": regime,
                    "progressive": format!("{:02}{number:05}", year % 100)},
    });
    // si emette solo ciò che diventa un XML valido
    fattura_pa(&data).map_err(AppError::InvoiceInvalid)?;
    let id: Uuid = sqlx::query_scalar(
        "insert into fiscal_document (legal_entity_id, kind, year, number, issued_on, issuer, recipient, lines,
                                      total_cents, data)
         values ($1, 'invoice', $2, $3, $4, $5, $6, $7, $8, $9) returning id",
    )
    .bind(i.legal_entity_id)
    .bind(year)
    .bind(number)
    .bind(issued_on)
    .bind(&data["issuer"])
    .bind(&data["recipient"])
    .bind(&data["lines"])
    .bind(total)
    .bind(&data)
    .fetch_one(&mut *tx)
    .await?;
    Ok(Invoice {
        id,
        number: shown,
        issued_on,
        total_cents: total,
    })
}

/// Fatture emesse a un'organizzazione, dalle più recenti. Permesso `person.read`.
#[utoipa::path(get, path = "/organizations/{id}/invoices", tag = "money", params(("id" = Uuid, Path)),
    security(("session" = [])), responses((status = 200, body = Vec<Invoice>)))]
pub async fn of_organization(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(organization): Path<Uuid>,
) -> Result<Json<Vec<Invoice>>, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let name: Option<String> = sqlx::query_scalar("select name from organization where id = $1")
        .bind(organization)
        .fetch_optional(&mut *tx)
        .await?;
    let name = name.ok_or(AppError::NotFound)?;
    // il destinatario è copiato nel documento: si riconosce dal nome e dagli identificativi di allora
    let rows = sqlx::query_as(
        "select d.id, d.year || '/' || lpad(d.number::text, 4, '0') as number, d.issued_on, d.total_cents
         from fiscal_document d, organization o
         where d.kind = 'invoice' and o.id = $1
           and (d.recipient ->> 'vat_number' = o.vat_number or d.recipient ->> 'tax_code' = o.tax_code
                or d.recipient ->> 'name' = $2)
         order by d.issued_on desc, d.number desc",
    )
    .bind(organization)
    .bind(name)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(rows))
}

/// L'XML FatturaPA della fattura, col nome che vuole lo SdI. Permesso `person.read`.
#[utoipa::path(get, path = "/invoices/{id}/xml", tag = "money", params(("id" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, description = "XML FatturaPA", content_type = "application/xml"), (status = 404, body = ErrorBody)))]
pub async fn xml(
    State(state): State<AppState>,
    current: CurrentAccount,
    Path(id): Path<Uuid>,
) -> Result<Response, AppError> {
    let mut tx = current.begin(&state.pool).await?;
    current.require(&mut tx, PERSON_READ).await?;
    let data: Value =
        sqlx::query_scalar("select data from fiscal_document where id = $1 and kind = 'invoice'")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(AppError::NotFound)?;
    tx.commit().await?;
    let xml = fattura_pa(&data).map_err(AppError::Internal)?;
    let name = format!(
        "IT{}_{}.xml",
        data["issuer"]["tax_code"].as_str().unwrap_or_default(),
        data["invoice"]["progressive"].as_str().unwrap_or_default()
    );
    Ok((
        [
            (header::CONTENT_TYPE, "application/xml".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{name}\""),
            ),
        ],
        xml,
    )
        .into_response())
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
        let line = |cents: i64, rate: f64, nature: Option<&str>| InvoiceLine {
            description: "x".into(),
            quantity: 2,
            unit_cents: cents,
            vat_rate: rate,
            vat_nature: nature.map(Into::into),
        };
        let s = summary(&[
            line(1000, 22.0, None),
            line(500, 22.0, None),
            line(4000, 0.0, Some("N4")),
        ]);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].2, s[0].3), (3000, 660));
        assert_eq!((s[1].2, s[1].3), (8000, 0));
    }
}

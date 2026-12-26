//! File tabellari per esportare e importare elenchi: CSV (separatore `;`, come lo apre Excel in
//! italiano) e XLSX con date vere. Le righe si costruiscono una volta e diventano l'uno o l'altro.

use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use chrono::NaiveDate;
use rust_xlsxwriter::{Format, Workbook};

use crate::error::AppError;

#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Empty,
    Text(String),
    Date(NaiveDate),
    /// Importo in centesimi: in Excel un numero con due decimali.
    Money(i64),
}

fn euros(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    format!("{sign}{},{:02}", cents.abs() / 100, cents.abs() % 100)
}

impl From<Option<String>> for Cell {
    fn from(value: Option<String>) -> Self {
        value.map_or(Cell::Empty, Cell::Text)
    }
}

impl From<Option<NaiveDate>> for Cell {
    fn from(value: Option<NaiveDate>) -> Self {
        value.map_or(Cell::Empty, Cell::Date)
    }
}

#[derive(
    Clone,
    Copy,
    Debug,
    serde::Deserialize,
    serde::Serialize,
    laravel::prelude::Enum,
    utoipa::ToSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum FileFormat {
    Csv,
    Xlsx,
    Pdf,
}

/// Pagina HTML dell'elenco per il PDF: intestazione con titolo e data, tabella a righe alterne.
const PDF_TABLE: &str = r#"<!doctype html><html lang="it"><head><meta charset="utf-8"><style>
body { font-family: "DejaVu Sans", sans-serif; font-size: 9pt; color: #1f1d1a; }
h1 { font-size: 13pt; margin: 0 0 2pt; } p { margin: 0 0 8pt; color: #6b655c; }
table { width: 100%; border-collapse: collapse; }
th { text-align: left; border-bottom: 1pt solid #1f1d1a; padding: 3pt 4pt; }
td { padding: 3pt 4pt; border-bottom: 0.5pt solid #e5e0d8; vertical-align: top; }
tr:nth-child(even) td { background: #faf7f2; }
.signs { display: flex; gap: 24pt; margin-top: 28pt; page-break-inside: avoid; }
.signs div { flex: 1; } .signs span { display: block; border-bottom: 0.5pt solid #1f1d1a; height: 28pt; }
</style></head><body>
<h1>{{ title }}</h1><p>{{ subtitle }}</p>
<table><thead><tr>{% for h in headers %}<th>{{ h }}</th>{% endfor %}</tr></thead>
<tbody>{% for row in rows %}<tr>{% for c in row %}<td>{{ c }}</td>{% endfor %}</tr>{% endfor %}</tbody>
</table>{% if signers %}<div class="signs">{% for s in signers %}<div>{{ s }}<span></span></div>{% endfor %}</div>{% endif %}
</body></html>"#;

/// Elenco pronto da scaricare: intestazioni e righe.
pub struct Table {
    pub name: String,
    pub headers: Vec<String>,
    pub rows: Vec<Vec<Cell>>,
    /// Registro da conservare (libro soci): il PDF esce in PDF/A-2b.
    pub archival: bool,
}

impl Table {
    pub fn to_csv(&self) -> Result<Vec<u8>, AppError> {
        let mut out = csv::WriterBuilder::new()
            .delimiter(b';')
            .from_writer(Vec::new());
        out.write_record(self.headers.iter().map(|h| no_formula(h)))
            .map_err(internal)?;
        for row in &self.rows {
            out.write_record(row.iter().map(|cell| match cell {
                Cell::Empty => String::new(),
                Cell::Text(t) => no_formula(t),
                Cell::Date(d) => d.format("%d/%m/%Y").to_string(),
                Cell::Money(c) => euros(*c),
            }))
            .map_err(internal)?;
        }
        let mut bytes = "\u{feff}".as_bytes().to_vec(); // BOM: Excel riconosce l'UTF-8
        bytes.extend(out.into_inner().map_err(internal)?);
        Ok(bytes)
    }

    pub fn to_xlsx(&self) -> Result<Vec<u8>, AppError> {
        let mut workbook = Workbook::new();
        let sheet = workbook.add_worksheet();
        let bold = Format::new().set_bold();
        let date = Format::new().set_num_format("dd/mm/yyyy");
        let money = Format::new().set_num_format("#,##0.00");
        for (c, h) in self.headers.iter().enumerate() {
            sheet
                .write_string_with_format(0, c as u16, h, &bold)
                .map_err(internal)?;
        }
        for (r, row) in self.rows.iter().enumerate() {
            let r = r as u32 + 1;
            for (c, cell) in row.iter().enumerate() {
                let c = c as u16;
                match cell {
                    Cell::Empty => {}
                    Cell::Text(t) => {
                        // il massimo di una cella: oltre, la libreria rifiuta tutto il file
                        let t: String = t.chars().take(32_767).collect();
                        sheet.write_string(r, c, t).map_err(internal)?;
                    }
                    Cell::Date(d) => {
                        sheet
                            .write_date_with_format(r, c, *d, &date)
                            .map_err(internal)?;
                    }
                    Cell::Money(cents) => {
                        sheet
                            .write_number_with_format(r, c, *cents as f64 / 100.0, &money)
                            .map_err(internal)?;
                    }
                }
            }
        }
        sheet.autofit();
        sheet.set_freeze_panes(1, 0).map_err(internal)?;
        workbook.save_to_buffer().map_err(internal)
    }

    /// Pagina HTML dell'elenco, con lo stesso motore dei modelli di documento.
    pub fn to_html(
        &self,
        title: &str,
        subtitle: &str,
        signers: &[String],
    ) -> Result<String, AppError> {
        let rows: Vec<Vec<String>> = self
            .rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|c| match c {
                        Cell::Empty => String::new(),
                        Cell::Text(t) => t.clone(),
                        Cell::Date(d) => d.format("%d/%m/%Y").to_string(),
                        Cell::Money(c) => euros(*c),
                    })
                    .collect()
            })
            .collect();
        crate::templates::render(
            PDF_TABLE,
            &serde_json::json!({"title": title, "subtitle": subtitle, "headers": self.headers, "rows": rows,
                                "signers": signers}),
        )
        .map_err(AppError::Internal)
    }

    /// Risposta da scaricare nel formato chiesto; il PDF passa dal servizio PDF.
    pub async fn download(
        &self,
        format: FileFormat,
        pdf_service: Option<&str>,
        title: &str,
    ) -> Result<Response, AppError> {
        self.download_signed(format, pdf_service, title, &[]).await
    }

    /// Come `download`, col PDF che chiude con gli spazi per le firme (es. il responsabile).
    pub async fn download_signed(
        &self,
        format: FileFormat,
        pdf_service: Option<&str>,
        title: &str,
        signers: &[String],
    ) -> Result<Response, AppError> {
        let (bytes, mime, ext) = match format {
            FileFormat::Pdf => {
                let subtitle = crate::tenancy::today_offline()
                    .format("%d/%m/%Y")
                    .to_string();
                let html = self.to_html(title, &subtitle, signers)?;
                let paper = if self.headers.len() > 6 {
                    crate::pdf::Paper::A4Landscape
                } else {
                    crate::pdf::Paper::A4
                };
                (
                    crate::pdf::render(pdf_service, html, paper, self.archival).await?,
                    "application/pdf",
                    "pdf",
                )
            }
            FileFormat::Csv => (self.to_csv()?, "text/csv; charset=utf-8", "csv"),
            FileFormat::Xlsx => (
                self.to_xlsx()?,
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
                "xlsx",
            ),
        };
        file(bytes, mime, &format!("{}.{ext}", self.name))
    }
}

/// Un file da scaricare, col suo tipo e il suo nome (senza virgolette né a capo).
pub(crate) fn file(bytes: Vec<u8>, mime: &'static str, name: &str) -> Result<Response, AppError> {
    let mut res = bytes.into_response();
    let headers = res.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    headers.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")).map_err(internal)?,
    );
    Ok(res)
}

/// Un testo che Excel leggerebbe come formula (`=`, `+`, `-`, `@`, tabulazione, a capo) parte con
/// un apostrofo: un cognome scritto da un modulo pubblico non diventa un link o un calcolo.
/// Numeri e telefoni (`-12,50`, `+39 333 1234567`) restano come sono.
fn no_formula(text: &str) -> String {
    let number = text
        .chars()
        .skip(1)
        .all(|c| c.is_ascii_digit() || matches!(c, ' ' | '.' | ','));
    if text.starts_with(['=', '@', '\t', '\r']) || (text.starts_with(['+', '-']) && !number) {
        format!("'{text}")
    } else {
        text.to_owned()
    }
}

fn internal(e: impl std::fmt::Display) -> AppError {
    AppError::Internal(e.to_string())
}

/// Righe lette da un file caricato (XLSX, o CSV con `;` o `,`): la prima riga sono le intestazioni.
/// Le date di Excel arrivano già come date.
pub fn read(bytes: &[u8]) -> Result<Vec<Vec<Cell>>, AppError> {
    if bytes.starts_with(b"PK") {
        read_xlsx(bytes)
    } else {
        read_csv(bytes)
    }
}

/// Un foglio più grande non è un elenco da importare. Il limite vale prima di costruire la griglia:
/// due sole celle in `A1` e `XFD1048576` chiederebbero a calamine 550 GB.
const MAX_ROWS: usize = 50_000;
const MAX_COLUMNS: usize = 500;
/// Celle della griglia, vuote comprese: righe e colonne al massimo insieme sarebbero 25 milioni.
const MAX_CELLS: usize = 2_000_000;
/// Byte del file una volta decompresso, e dei testi delle celle (che ripetono le stringhe comuni).
const MAX_UNPACKED: u64 = 100 << 20;

/// Un XLSX è uno zip: 2 MB possono diventare gigabyte, e calamine li leggerebbe tutti in memoria.
fn check_unpacked(bytes: &[u8]) -> Result<(), AppError> {
    use std::io::Read as _;
    let unreadable = |_| AppError::ImportUnreadable;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(unreadable)?;
    let mut left = MAX_UNPACKED;
    for n in 0..archive.len() {
        let entry = archive.by_index(n).map_err(unreadable)?;
        // si contano i byte veri: la misura dichiarata la sceglie chi fa il file
        let read = std::io::copy(&mut entry.take(left + 1), &mut std::io::sink())
            .map_err(|_| AppError::ImportUnreadable)?;
        left = left.checked_sub(read).ok_or(AppError::ImportUnreadable)?;
    }
    Ok(())
}

fn read_xlsx(bytes: &[u8]) -> Result<Vec<Vec<Cell>>, AppError> {
    use calamine::{Data, Reader, Xlsx};
    let unreadable = |_| AppError::ImportUnreadable;
    check_unpacked(bytes)?;
    let mut text = 0;
    let mut workbook = Xlsx::new(std::io::Cursor::new(bytes.to_vec())).map_err(unreadable)?;
    let sheet = workbook
        .sheet_names()
        .first()
        .cloned()
        .ok_or(AppError::ImportUnreadable)?;
    let mut reader = workbook
        .worksheet_cells_reader(&sheet)
        .map_err(unreadable)?;
    // le celle arrivano sparse: la griglia parte dalla prima riga e colonna usate, come un range
    let mut cells = vec![];
    let (mut top, mut left, mut bottom, mut right) = (usize::MAX, usize::MAX, 0, 0);
    while let Some(cell) = reader.next_cell().map_err(unreadable)? {
        let (row, col) = cell.get_position();
        let (row, col) = (row as usize, col as usize);
        (top, left) = (top.min(row), left.min(col));
        (bottom, right) = (bottom.max(row), right.max(col));
        if bottom - top >= MAX_ROWS || right - left >= MAX_COLUMNS {
            return Err(AppError::ImportUnreadable);
        }
        let value = Data::from(cell.get_value().clone());
        if let Data::String(s) = &value {
            text += s.len() as u64;
        }
        if text > MAX_UNPACKED || cells.len() >= MAX_CELLS {
            return Err(AppError::ImportUnreadable);
        }
        let value = match value {
            Data::Empty => continue,
            Data::DateTime(d) => d
                .as_datetime()
                .map_or(Cell::Empty, |dt| Cell::Date(dt.date())),
            Data::Float(f) if f.fract() == 0.0 => Cell::Text(format!("{}", f as i64)),
            other => Cell::Text(other.to_string()),
        };
        cells.push((row, col, value));
    }
    if top == usize::MAX {
        return Ok(vec![]);
    }
    if (right - left + 1) * (bottom - top + 1) > MAX_CELLS {
        return Err(AppError::ImportUnreadable);
    }
    let mut grid = vec![vec![Cell::Empty; right - left + 1]; bottom - top + 1];
    for (row, col, value) in cells {
        grid[row - top][col - left] = value;
    }
    Ok(grid)
}

fn read_csv(bytes: &[u8]) -> Result<Vec<Vec<Cell>>, AppError> {
    let text = std::str::from_utf8(bytes.strip_prefix("\u{feff}".as_bytes()).unwrap_or(bytes))
        .map_err(|_| AppError::ImportUnreadable)?;
    let first_line = text.lines().next().unwrap_or_default();
    let delimiter = if first_line.matches(';').count() >= first_line.matches(',').count() {
        b';'
    } else {
        b','
    };
    csv::ReaderBuilder::new()
        .delimiter(delimiter)
        .has_headers(false)
        .flexible(true)
        .from_reader(text.as_bytes())
        .records()
        .map(|record| {
            record
                .map(|r| {
                    r.iter()
                        .map(|v| {
                            let v = v.trim();
                            if v.is_empty() {
                                Cell::Empty
                            } else {
                                Cell::Text(v.to_owned())
                            }
                        })
                        .collect()
                })
                .map_err(|_| AppError::ImportUnreadable)
        })
        .collect()
}

/// Data scritta a mano: `31/12/2020`, `31-12-2020`, `31.12.2020` o `2020-12-31`.
pub fn parse_date(text: &str) -> Option<NaiveDate> {
    let text = text.trim();
    ["%d/%m/%Y", "%d-%m-%Y", "%d.%m.%Y", "%Y-%m-%d"]
        .iter()
        .find_map(|f| NaiveDate::parse_from_str(text, f).ok())
        // `%Y` legge anche `+12025` o `-5`: oltre i quattro anni a cifre le date dei modelli
        // (jiff) non arrivano, e una data così è comunque un errore di battitura
        .filter(|d| (1..=9999).contains(&chrono::Datelike::year(d)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> Table {
        Table {
            name: "persone".into(),
            headers: vec!["Cognome".into(), "Nascita".into()],
            rows: vec![vec![
                Cell::Text("D'Àngelo; Rossi".into()),
                Cell::Date(NaiveDate::from_ymd_opt(2012, 9, 5).unwrap()),
            ]],
            archival: false,
        }
    }

    #[test]
    fn firme_in_fondo_al_pdf() {
        let t = table();
        let signed = t
            .to_html("Verbale", "oggi", &["Il responsabile".into()])
            .unwrap();
        assert!(signed.contains("class=\"signs\"><div>Il responsabile<span>"));
        assert!(
            !t.to_html("Elenco", "oggi", &[])
                .unwrap()
                .contains("class=\"signs\"")
        );
    }

    #[test]
    fn csv_andata_e_ritorno() {
        let rows = read(&table().to_csv().unwrap()).unwrap();
        assert_eq!(rows[0][0], Cell::Text("Cognome".into()));
        assert_eq!(rows[1][0], Cell::Text("D'Àngelo; Rossi".into()));
        assert_eq!(
            parse_date("05/09/2012"),
            NaiveDate::from_ymd_opt(2012, 9, 5)
        );
    }

    #[test]
    fn xlsx_con_date_vere() {
        let rows = read(&table().to_xlsx().unwrap()).unwrap();
        assert_eq!(
            rows[1][1],
            Cell::Date(NaiveDate::from_ymd_opt(2012, 9, 5).unwrap())
        );
    }

    #[test]
    fn xlsx_enorme_rifiutato_senza_allocare() {
        let mut book = rust_xlsxwriter::Workbook::new();
        let sheet = book.add_worksheet();
        sheet.write_string(0, 0, "A1").unwrap();
        sheet.write_string(1_048_575, 16_383, "XFD1048576").unwrap();
        let bytes = book.save_to_buffer().unwrap();
        assert!(matches!(read(&bytes), Err(AppError::ImportUnreadable)));
    }

    #[test]
    fn csv_senza_formule() {
        let t = Table {
            name: "persone".into(),
            headers: vec!["Cognome".into()],
            rows: vec![
                vec![Cell::Text("=HYPERLINK(\"http://x\")".into())],
                vec![Cell::Text("Rossi".into())],
            ],
            archival: false,
        };
        let rows = read(&t.to_csv().unwrap()).unwrap();
        assert_eq!(rows[1][0], Cell::Text("'=HYPERLINK(\"http://x\")".into()));
        assert_eq!(rows[2][0], Cell::Text("Rossi".into()));
        assert_eq!(no_formula("+39 333 1234567"), "+39 333 1234567");
        assert_eq!(no_formula("-cmd|' /C calc'!A0"), "'-cmd|' /C calc'!A0");
    }

    #[test]
    fn csv_con_virgole() {
        let rows = read(b"Nome,Cognome\nAnna,Rossi\n").unwrap();
        assert_eq!(
            rows[1],
            vec![Cell::Text("Anna".into()), Cell::Text("Rossi".into())]
        );
    }

    #[test]
    fn date_fuori_dagli_anni_a_quattro_cifre() {
        assert_eq!(parse_date("+12025-01-01"), None);
        assert_eq!(parse_date("01/01/-5"), None);
        assert_eq!(parse_date("01/01/0000"), None);
        assert!(parse_date("31/12/9999").is_some());
    }

    /// Uno zip di zeri: pochi KB che diventano `size` byte.
    fn bomb(size: usize) -> Vec<u8> {
        use std::io::Write as _;
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("xl/sharedStrings.xml", options).unwrap();
        for _ in 0..size >> 20 {
            zip.write_all(&[0; 1 << 20]).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn xlsx_che_si_gonfia_rifiutato() {
        assert!(check_unpacked(&bomb(10 << 20)).is_ok());
        assert!(check_unpacked(&bomb(110 << 20)).is_err());
    }
}

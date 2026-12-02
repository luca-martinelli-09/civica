//! Tessere di affiliazione: la tabella per il portale dell'ente di affiliazione.

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use uuid::Uuid;

use crate::error::AppError;
use crate::models;
use crate::tabular::{Cell, Table};

/// La tabella delle tessere per l'ente di affiliazione, senza permessi né transazione.
pub(crate) async fn cards_table(
    _locale: &str,
    affiliation_body_id: Uuid,
    season_id: Option<Uuid>,
) -> Result<Table, AppError> {
    let body = models::AffiliationBody::find(affiliation_body_id)
        .await?
        .ok_or(AppError::NotFound)?
        .code;
    type Row = (
        String,
        String,
        Option<String>,
        Option<String>,
        Option<NaiveDate>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        Option<String>,
        NaiveDate,
        NaiveDate,
    );
    // SQL: anagrafica dalla join con la persona, ordinate per cognome e nome
    let rows: Vec<Row> = crate::sql::query(
        "select p.last_name, p.first_name, p.tax_code, p.sex, p.birth_date, p.birth_place, p.citizenship, p.street,
                p.postal_code, p.city, p.province, p.email, c.card_number, c.card_type, c.valid_from, c.valid_to
         from card c join person p on p.tenant_id = c.tenant_id and p.id = c.person_id
         where c.affiliation_body_id = $1 and ($2::uuid is null or c.season_id = $2) and p.deleted_at is null
         order by p.last_name, p.first_name",
    )
    .bind(affiliation_body_id)
    .bind(season_id).all()
    .await?;
    let text = |v: Option<String>| v.map_or(Cell::Empty, Cell::Text);
    Ok(Table {
        name: format!("tessere-{body}-{}", crate::tenancy::today_offline()),
        headers: [
            "Cognome",
            "Nome",
            "Codice fiscale",
            "Sesso",
            "Data di nascita",
            "Luogo di nascita",
            "Cittadinanza",
            "Indirizzo",
            "CAP",
            "Comune",
            "Provincia",
            "Email",
            "Numero tessera",
            "Tipo tessera",
            "Dal",
            "Al",
        ]
        .map(String::from)
        .to_vec(),
        rows: rows
            .into_iter()
            .map(|r| {
                vec![
                    Cell::Text(r.0),
                    Cell::Text(r.1),
                    text(r.2),
                    text(r.3),
                    r.4.map_or(Cell::Empty, Cell::Date),
                    text(r.5),
                    text(r.6),
                    text(r.7),
                    text(r.8),
                    text(r.9),
                    text(r.10),
                    text(r.11),
                    text(r.12),
                    text(r.13),
                    Cell::Date(r.14),
                    Cell::Date(r.15),
                ]
            })
            .collect(),
        archival: false,
    })
}

//! Il libro soci: l'ammissione col primo numero libero dell'entità (usata da ammissioni, quote e
//! import) e gli errori di vincolo delle tessere.

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use uuid::Uuid;

use crate::error::AppError;
use crate::membership;
use crate::models::{LegalEntity, Membership};
use crate::support::time::to_naive;
use crate::tabular::{Cell, Table};

pub(crate) fn slug_ok(code: &str) -> bool {
    !code.is_empty()
        && code
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

pub(crate) fn conflict(e: laravel::Error) -> AppError {
    match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::CodeTaken,
        Some(db) if db.is_check_violation() || db.is_foreign_key_violation() => {
            AppError::MembershipInvalid
        }
        _ => e.into(),
    }
}

pub(crate) struct NewMembership<'a> {
    pub legal_entity_id: Uuid,
    pub person_id: Uuid,
    pub membership_type_id: Uuid,
    pub category: &'a str,
    pub admitted_on: NaiveDate,
    pub admission_ref: Option<&'a str>,
    /// Vuoto = ammesso al pagamento, da ratificare.
    pub ratified_on: Option<NaiveDate>,
    pub application_id: Option<Uuid>,
}

/// Scrive un socio nel libro con il primo numero libero dell'entità e ne calcola lo stato.
pub(crate) async fn insert_membership(m: &NewMembership<'_>) -> Result<Uuid, AppError> {
    if m.category.trim().is_empty() {
        return Err(AppError::MembershipInvalid);
    }
    // numeri senza buchi né doppioni anche con due ammissioni contemporanee
    // SQL: lucchetto consultivo del database
    crate::sql::query("select pg_advisory_xact_lock(hashtext($1::text))")
        .bind(m.legal_entity_id)
        .exec()
        .await?;
    // SQL: `insert … select` col numero successivo in una sola istruzione
    let id: Uuid = crate::sql::query(
        "insert into membership (legal_entity_id, person_id, membership_type_id, category, admitted_on, admission_ref,
                                 ratified_on, application_id, member_number)
         select $1, $2, $3, $4, $5, $6, $7, $8, coalesce(max(member_number), 0) + 1 from membership where legal_entity_id = $1
         returning id",
    )
    .bind(m.legal_entity_id)
    .bind(m.person_id)
    .bind(m.membership_type_id)
    .bind(m.category.trim())
    .bind(m.admitted_on)
    .bind(m.admission_ref)
    .bind(m.ratified_on)
    .bind(m.application_id).scalar_one()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::AlreadyMember,
        _ => conflict(e),
    })?;
    let today = crate::tenancy::today().await?;
    membership::recompute(Some(id), today, "ammissione").await?;
    Ok(id)
}

/// La tabella del libro soci dell'entità, senza permessi né transazione.
pub(crate) async fn members_book_table(
    _locale: &str,
    legal_entity_id: Uuid,
) -> Result<Table, AppError> {
    LegalEntity::find(legal_entity_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let members = Membership::query()
        .filter(Membership::legal_entity_id.eq(legal_entity_id))
        .order_by(Membership::member_number)
        .with(Membership::person)
        .get()
        .await?;
    let text = |v: Option<String>| v.map_or(Cell::Empty, Cell::Text);
    let date =
        |d: Option<laravel::time::civil::Date>| d.map_or(Cell::Empty, |d| Cell::Date(to_naive(d)));
    Ok(Table {
        name: format!("libro-soci-{}", crate::tenancy::today_offline()),
        headers: [
            "N.",
            "Cognome",
            "Nome",
            "Codice fiscale",
            "Nascita",
            "Ammissione",
            "Delibera",
            "Categoria",
            "Cessazione",
            "Causale",
        ]
        .map(String::from)
        .to_vec(),
        rows: members
            .into_iter()
            .map(|m| {
                let person = &*m.person;
                vec![
                    Cell::Text(m.member_number.to_string()),
                    Cell::Text(person.last_name.clone()),
                    Cell::Text(person.first_name.clone()),
                    text(person.tax_code.clone()),
                    date(person.birth_date),
                    match m.admitted_on {
                        Some(on) => Cell::Date(to_naive(on)),
                        None => text(m.admitted_year.map(|y| y.to_string())),
                    },
                    text(m.admission_ref),
                    Cell::Text(m.category),
                    date(m.ended_on),
                    text(m.end_reason),
                ]
            })
            .collect(),
        archival: true,
    })
}

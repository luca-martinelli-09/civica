//! Il libro soci: l'ammissione col primo numero libero dell'entità (usata da ammissioni, quote e
//! import) e gli errori di vincolo delle tessere.

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use uuid::Uuid;

use crate::error::AppError;
use crate::membership;
use crate::models::LegalEntity;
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

/// Chi entra nel libro: una persona, o un ente col suo rappresentante.
#[derive(Clone, Copy)]
pub(crate) struct Admittee {
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    pub representative_person_id: Option<Uuid>,
}

impl Admittee {
    pub fn person(id: Uuid) -> Self {
        Self {
            person_id: Some(id),
            organization_id: None,
            representative_person_id: None,
        }
    }

    pub fn party_id(&self) -> Uuid {
        self.person_id
            .or(self.organization_id)
            .expect("una delle due c'è sempre")
    }
}

/// Dal soggetto della richiesta (`party_id`, o la vecchia `person_id`) al socio: un ente si ammette
/// solo se l'entità lo prevede (art. 35 c. 3 CTS, senza controllo del limite) e col rappresentante.
pub(crate) async fn admittee(
    legal_entity_id: Uuid,
    party_id: Option<Uuid>,
    person_id: Option<Uuid>,
    representative_person_id: Option<Uuid>,
) -> Result<Admittee, AppError> {
    let pair = match (party_id, person_id) {
        (Some(party), _) => crate::actions::parties::pair(Some(party), None).await?,
        (None, Some(person)) => return Ok(Admittee::person(person)),
        (None, None) => return Err(AppError::MembershipInvalid),
    };
    if let Some(person) = pair.person_id {
        return Ok(Admittee::person(person));
    }
    let admits = LegalEntity::find(legal_entity_id)
        .await?
        .ok_or(AppError::MembershipInvalid)?
        .admits_entity_members;
    if !admits {
        return Err(AppError::EntityMembersNotAdmitted);
    }
    let representative = representative_person_id.ok_or(AppError::RepresentativeRequired)?;
    Ok(Admittee {
        person_id: None,
        organization_id: pair.organization_id,
        representative_person_id: Some(representative),
    })
}

pub(crate) struct NewMembership<'a> {
    pub legal_entity_id: Uuid,
    pub admittee: Admittee,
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
        "insert into membership (legal_entity_id, person_id, organization_id, representative_person_id, membership_type_id,
                                 category, admitted_on, admission_ref, ratified_on, application_id, member_number)
         select $1, $2, $9, $10, $3, $4, $5, $6, $7, $8, coalesce(max(member_number), 0) + 1 from membership where legal_entity_id = $1
         returning id",
    )
    .bind(m.legal_entity_id)
    .bind(m.admittee.person_id)
    .bind(m.membership_type_id)
    .bind(m.category.trim())
    .bind(m.admitted_on)
    .bind(m.admission_ref)
    .bind(m.ratified_on)
    .bind(m.application_id)
    .bind(m.admittee.organization_id)
    .bind(m.admittee.representative_person_id)
    .scalar_one()
    .await
    .map_err(|e| match crate::sql::db_error(&e) {
        Some(db) if db.is_unique_violation() => AppError::AlreadyMember,
        _ => conflict(e),
    })?;
    let today = crate::tenancy::today().await?;
    membership::recompute(Some(id), today, "ammissione").await?;
    Ok(id)
}

#[derive(sqlx::FromRow)]
struct BookRow {
    member_number: i32,
    last_name: String,
    first_name: Option<String>,
    tax_code: Option<String>,
    birth_date: Option<NaiveDate>,
    admitted_on: Option<NaiveDate>,
    admitted_year: Option<i16>,
    admission_ref: Option<String>,
    category: String,
    ended_on: Option<NaiveDate>,
    end_reason: Option<String>,
    representative: Option<String>,
}

/// La tabella del libro soci dell'entità, senza permessi né transazione.
pub(crate) async fn members_book_table(
    _locale: &str,
    legal_entity_id: Uuid,
) -> Result<Table, AppError> {
    LegalEntity::find(legal_entity_id)
        .await?
        .ok_or(AppError::NotFound)?;
    // SQL: persona o ente, col rappresentante dell'ente
    let members: Vec<BookRow> = crate::sql::query(
        "select m.member_number, coalesce(p.last_name, o.name) as last_name, p.first_name,
                coalesce(p.tax_code, o.tax_code, o.vat_number) as tax_code, p.birth_date,
                m.admitted_on, m.admitted_year, m.admission_ref, m.category, m.ended_on, m.end_reason,
                nullif(concat_ws(' ', r.first_name, r.last_name), '') as representative
         from membership m
         left join person p on p.tenant_id = m.tenant_id and p.id = m.person_id
         left join organization o on o.tenant_id = m.tenant_id and o.id = m.organization_id
         left join person r on r.tenant_id = m.tenant_id and r.id = m.representative_person_id
         where m.legal_entity_id = $1
         order by m.member_number",
    )
    .bind(legal_entity_id)
    .all()
    .await?;
    let text = |v: Option<String>| v.map_or(Cell::Empty, Cell::Text);
    let date = |d: Option<NaiveDate>| d.map_or(Cell::Empty, Cell::Date);
    Ok(Table {
        name: format!("libro-soci-{}", crate::tenancy::today_offline()),
        headers: [
            "N.",
            "Cognome o ente",
            "Nome",
            "Codice fiscale",
            "Nascita",
            "Ammissione",
            "Delibera",
            "Categoria",
            "Cessazione",
            "Causale",
            "Rappresentante dell'ente",
        ]
        .map(String::from)
        .to_vec(),
        rows: members
            .into_iter()
            .map(|m| {
                vec![
                    Cell::Text(m.member_number.to_string()),
                    Cell::Text(m.last_name),
                    text(m.first_name),
                    text(m.tax_code),
                    date(m.birth_date),
                    match m.admitted_on {
                        Some(on) => Cell::Date(on),
                        None => text(m.admitted_year.map(|y| y.to_string())),
                    },
                    text(m.admission_ref),
                    Cell::Text(m.category),
                    date(m.ended_on),
                    text(m.end_reason),
                    text(m.representative),
                ]
            })
            .collect(),
        archival: true,
    })
}

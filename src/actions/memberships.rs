//! Il libro soci: l'ammissione col primo numero libero dell'entità (usata da ammissioni, quote e
//! import) e gli errori di vincolo delle tessere.

use crate::sql::Fetch as _;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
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

/// Dal soggetto della richiesta (`party_id`) al socio: un ente si ammette
/// solo se l'entità lo prevede (art. 35 c. 3 CTS, senza controllo del limite) e col rappresentante.
pub(crate) async fn admittee(
    legal_entity_id: Uuid,
    party_id: Uuid,
    representative_person_id: Option<Uuid>,
) -> Result<Admittee, AppError> {
    let pair = crate::actions::parties::pair(Some(party_id)).await?;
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
                                 category, admitted_on, admission_ref, ratified_on, application_id, member_number, custom)
         select $1, $2, $9, $10, $3, $4, $5, $6, $7, $8, coalesce(max(member_number), 0) + 1,
                coalesce((select a.custom from membership_application a where a.id = $8), '{}')
         from membership where legal_entity_id = $1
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

/// Quali rapporti: in corso, cessati o tutti.
#[derive(
    Clone, Copy, PartialEq, Eq, Serialize, Deserialize, laravel::prelude::Enum, utoipa::ToSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MemberRelation {
    Active,
    Ended,
    All,
}

/// I filtri del libro soci, gli stessi nell'elenco a pagine (`/members`) e nel libro da stampare
/// (`/memberships/book`): ciò che si stampa è ciò che si vede filtrato, in tutte le pagine.
#[laravel::query]
#[derive(utoipa::IntoParams, Default)]
#[into_params(parameter_in = Query)]
pub struct MemberFilters {
    /// Cerca in nome, cognome, nome dell'ente e numero socio (ogni parola).
    pub q: Option<String>,
    /// Rapporti: `active` (predefinito nell'elenco), `ended`, `all` (predefinito nel libro).
    #[param(nullable, inline)]
    pub relation: Option<MemberRelation>,
    /// Codice dello stato.
    pub status: Option<String>,
    /// Filtri chiesti vuoti, coi nomi separati da virgola: `status` (soci senza uno stato).
    pub empty: Option<String>,
    /// Codice della categoria.
    pub category: Option<String>,
    /// Quota pagata: coperti oggi (`true`) o no (`false`).
    pub fee_paid: Option<bool>,
    /// Ammessi dal giorno, compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub admitted_from: Option<laravel::time::civil::Date>,
    /// Ammessi fino al giorno, compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub admitted_to: Option<laravel::time::civil::Date>,
    /// Copertura della quota fino a un giorno da, compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub covered_from: Option<laravel::time::civil::Date>,
    /// Copertura della quota fino a un giorno fino a, compreso.
    #[param(nullable, value_type = Option<NaiveDate>)]
    pub covered_to: Option<laravel::time::civil::Date>,
}

/// La fine dell'ultimo periodo coperto del socio `m`.
const COVERED: &str = "(select max(ends_on) from membership_period x where x.tenant_id = m.tenant_id and x.membership_id = m.id)";

impl MemberFilters {
    /// Le condizioni sul socio `m` (con la persona `p` e l'ente `o`), legate da `bind` ai
    /// parametri da `$from` a `$from + 9`.
    pub(crate) fn sql(from: usize) -> String {
        let n = |i: usize| from + i;
        format!(
            "concat_ws(' ', p.first_name, p.last_name, o.name, m.member_number::text) ilike all(${a}::text[])
             and case ${b}::text when 'ended' then m.ended_on is not null when 'all' then true
                                 else m.ended_on is null end
             and (${c}::text is null or m.status_code = ${c})
             and (${d}::text is null or m.category = ${d})
             and (${e}::bool is null
                  or coalesce({COVERED} >= (now() at time zone 'Europe/Rome')::date, false) = ${e})
             and (${f}::date is null or m.admitted_on >= ${f})
             and (${g}::date is null or m.admitted_on <= ${g})
             and (${h}::date is null or {COVERED} >= ${h})
             and (${i}::date is null or {COVERED} <= ${i})
             and (not ${j}::bool or m.status_code is null)",
            a = n(0),
            b = n(1),
            c = n(2),
            d = n(3),
            e = n(4),
            f = n(5),
            g = n(6),
            h = n(7),
            i = n(8),
            j = n(9),
        )
    }

    /// Se si chiedono i soci senza uno stato (`empty=status`).
    pub(crate) fn without_status(&self) -> laravel::Result<bool> {
        Ok(!crate::pagination::empty_filters(self.empty.as_deref(), &["status"])?.is_empty())
    }

    /// I valori dei parametri di `sql`, in ordine; `relation` assente vale `default`.
    pub(crate) fn bind(
        &self,
        query: crate::sql::Query,
        default: MemberRelation,
        without_status: bool,
    ) -> crate::sql::Query {
        let text = |v: &Option<String>| {
            v.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let day = |d: Option<laravel::time::civil::Date>| d.map(crate::support::time::to_naive);
        let relation = match self.relation.unwrap_or(default) {
            MemberRelation::Active => "active",
            MemberRelation::Ended => "ended",
            MemberRelation::All => "all",
        };
        query
            .bind(crate::actions::persons::search_words(self.q.as_deref()))
            .bind(relation)
            .bind(text(&self.status))
            .bind(text(&self.category))
            .bind(self.fee_paid)
            .bind(day(self.admitted_from))
            .bind(day(self.admitted_to))
            .bind(day(self.covered_from))
            .bind(day(self.covered_to))
            .bind(without_status)
    }
}

/// La tabella del libro soci dell'entità, senza permessi né transazione: tutti i soci, o quelli
/// dei filtri.
pub(crate) async fn members_book_table(
    _locale: &str,
    legal_entity_id: Uuid,
    filters: Option<&MemberFilters>,
) -> Result<Table, AppError> {
    LegalEntity::find(legal_entity_id)
        .await?
        .ok_or(AppError::NotFound)?;
    // SQL: persona o ente, col rappresentante dell'ente
    let all = MemberFilters::default();
    let query = crate::sql::query_built(&format!(
        "select m.member_number, coalesce(p.last_name, o.name) as last_name, p.first_name,
                coalesce(p.tax_code, o.tax_code, o.vat_number) as tax_code, p.birth_date,
                m.admitted_on, m.admitted_year, m.admission_ref, m.category, m.ended_on, m.end_reason,
                nullif(concat_ws(' ', r.first_name, r.last_name), '') as representative
         from membership m
         left join person p on p.tenant_id = m.tenant_id and p.id = m.person_id
         left join organization o on o.tenant_id = m.tenant_id and o.id = m.organization_id
         left join person r on r.tenant_id = m.tenant_id and r.id = m.representative_person_id
         where m.legal_entity_id = $1 and {}
         order by m.member_number",
        MemberFilters::sql(2)
    ))
    .bind(legal_entity_id);
    let filters = filters.unwrap_or(&all);
    let without_status = filters.without_status()?;
    let members: Vec<BookRow> = filters
        .bind(query, MemberRelation::All, without_status)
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

/// Fissa a mano lo stato `code` di un socio. Uno stato che chiude il rapporto (recesso,
/// esclusione, decadenza) chiede la delibera e scrive la cessazione con la sua causale.
/// Lo usano lo stato fissato a mano, la decadenza in blocco e le modifiche in massa.
pub async fn set_manual(
    mut member: crate::models::Membership,
    code: &str,
    reason: &str,
    decision_ref: Option<&str>,
    ended_on: Option<laravel::time::civil::Date>,
) -> Result<(), AppError> {
    let id = member.id;
    // la regola manuale del tipo di tessera, altrimenti quella generale dell'entità
    let (ends, end_reason) = crate::actions::data::memberships::manual_rule(
        member.legal_entity_id,
        code,
        member.membership_type_id,
    )
    .await?
    .ok_or(AppError::MembershipInvalid)?;
    let decision_ref = decision_ref.map(str::trim).filter(|r| !r.is_empty());
    // nessun socio esce dal libro (recesso, esclusione, decadenza) senza la delibera
    if ends && decision_ref.is_none() {
        return Err(AppError::ResolutionRequired);
    }
    let old = member.status_code.clone();
    let mut change = member
        .update()
        .status_code(code.to_owned())
        .status_is_manual(true);
    if ends {
        let ended_on = match ended_on {
            Some(day) => crate::support::time::to_naive(day),
            None => crate::tenancy::today().await?,
        };
        change = change
            .ended_on(crate::support::time::from_naive(ended_on))
            .end_reason(end_reason)
            .end_ref(decision_ref.map(str::to_owned));
    }
    change.await.map_err(conflict)?;
    laravel::model::create!(crate::models::MembershipStatusChange {
        membership_id: id,
        from_code: old,
        to_code: code,
        reason: reason,
        decision_ref: decision_ref.map(str::to_owned),
    })
    .await?;
    Ok(())
}

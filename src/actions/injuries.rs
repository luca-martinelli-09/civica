//! Registro infortuni: le righe con i nomi di persona, attività e polizza, e la tabella da scaricare.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::error::AppError;
use crate::sql::Fetch as _;
use crate::tabular::{Cell, Table};

/// Gli stati della denuncia all'assicurazione, con il nome nei file.
pub(crate) const CLAIM_STATUSES: &[(&str, &str)] = &[
    ("to_report", "Da denunciare"),
    ("reported", "Denunciato"),
    ("settled", "Liquidato"),
    ("rejected", "Respinto"),
    ("not_needed", "Non serve"),
];

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct InjuryRow {
    pub id: Uuid,
    pub person_id: Uuid,
    pub person_name: String,
    pub occurred_on: NaiveDate,
    /// Ora locale, se si sa (`18:30`).
    pub occurred_time: Option<String>,
    pub offer_id: Option<Uuid>,
    pub offer_name: Option<String>,
    pub occurrence_id: Option<Uuid>,
    /// L'inizio della lezione in cui è successo.
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub occurrence_starts_at: Option<DateTime<Utc>>,
    pub place: Option<String>,
    pub description: String,
    pub insurance_policy_id: Option<Uuid>,
    /// Compagnia e numero della polizza.
    pub policy_name: Option<String>,
    /// `to_report`, `reported`, `settled`, `rejected`, `not_needed`.
    pub claim_status: String,
    pub claim_number: Option<String>,
    pub claimed_on: Option<NaiveDate>,
    pub note: Option<String>,
    /// Quanti allegati ha.
    pub files: i64,
}

/// I filtri del registro; vuoti, tutti gli infortuni che chi accede può vedere.
#[derive(Default)]
pub(crate) struct InjuryFilter<'a> {
    pub id: Option<Uuid>,
    pub person_id: Option<Uuid>,
    pub claim_status: Option<&'a str>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub q: Option<&'a str>,
}

/// Gli infortuni, dal più recente.
pub(crate) async fn list(locale: &str, f: &InjuryFilter<'_>) -> laravel::Result<Vec<InjuryRow>> {
    // SQL: nomi da persona, attività e polizza, filtri facoltativi, il contratto in chrono
    crate::sql::query(
        "select i.id, i.person_id, p.first_name || ' ' || p.last_name as person_name, i.occurred_on, i.occurred_time,
                i.offer_id, coalesce(f.name_i18n ->> $1, f.name_i18n ->> 'it') as offer_name,
                i.occurrence_id, o.starts_at as occurrence_starts_at, i.place, i.description,
                i.insurance_policy_id, y.insurer || ' ' || y.number as policy_name,
                i.claim_status, i.claim_number, i.claimed_on, i.note,
                (select count(*) from media m where m.model_type = 'injury' and m.model_id = i.id) as files
         from injury i
         join person p on p.tenant_id = i.tenant_id and p.id = i.person_id
         left join offer f on f.tenant_id = i.tenant_id and f.id = i.offer_id
         left join occurrence o on o.tenant_id = i.tenant_id and o.id = i.occurrence_id
         left join insurance_policy y on y.tenant_id = i.tenant_id and y.id = i.insurance_policy_id
         where p.deleted_at is null
           and ($2::uuid is null or i.id = $2)
           and ($3::uuid is null or i.person_id = $3)
           and ($4::text is null or i.claim_status = $4)
           and ($5::date is null or i.occurred_on >= $5)
           and ($6::date is null or i.occurred_on <= $6)
           and concat_ws(' ', p.first_name, p.last_name, i.description, i.place, i.claim_number) ilike all($7::text[])
         order by i.occurred_on desc, i.created_at desc",
    )
    .bind(locale)
    .bind(f.id)
    .bind(f.person_id)
    .bind(f.claim_status)
    .bind(f.from)
    .bind(f.to)
    .bind(crate::actions::persons::search_words(f.q))
    .all()
    .await
}

/// Il registro come tabella, per il periodo.
pub(crate) async fn injuries_table(
    locale: &str,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
) -> Result<Table, AppError> {
    let rows = list(
        locale,
        &InjuryFilter {
            from,
            to,
            ..Default::default()
        },
    )
    .await?;
    Ok(Table {
        name: format!("registro-infortuni-{}", crate::tenancy::today_offline()),
        headers: [
            "Data",
            "Ora",
            "Persona",
            "Attività",
            "Luogo",
            "Descrizione",
            "Polizza",
            "Denuncia",
            "Numero pratica",
            "Denunciato il",
            "Note",
        ]
        .map(String::from)
        .to_vec(),
        rows: rows
            .into_iter()
            .map(|r| {
                let status = CLAIM_STATUSES
                    .iter()
                    .find(|(code, _)| *code == r.claim_status)
                    .map_or(r.claim_status.clone(), |(_, label)| (*label).to_owned());
                vec![
                    Cell::Date(r.occurred_on),
                    r.occurred_time.into(),
                    Cell::Text(r.person_name),
                    r.offer_name.into(),
                    r.place.into(),
                    Cell::Text(r.description),
                    r.policy_name.into(),
                    Cell::Text(status),
                    r.claim_number.into(),
                    r.claimed_on.into(),
                    r.note.into(),
                ]
            })
            .collect(),
        archival: false,
    })
}

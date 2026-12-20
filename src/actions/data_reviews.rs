//! Le richieste di revisione dei dati: la segreteria chiede a una persona, con un motivo, di
//! controllare i propri dati nel portale; chi accede conferma (anche senza cambiare nulla) e la
//! richiesta si chiude. Al massimo una aperta per persona; quelle confermate restano come storico.
//! Le usano la scheda della persona, la modifica in massa e il portale.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::error::AppError;
use crate::sql::Fetch as _;

/// Caratteri al massimo del motivo.
const MAX_REASON: usize = 1000;

#[derive(Serialize, utoipa::ToSchema)]
pub struct DataReview {
    pub id: Uuid,
    pub reason: String,
    pub created_at: DateTime<Utc>,
    /// Chi l'ha chiesta (nome della persona dell'account), se c'è ancora.
    pub created_by: Option<String>,
    /// Assente finché è aperta.
    pub completed_at: Option<DateTime<Utc>>,
    /// Chi l'ha confermata dal portale: la persona o un tutore.
    pub completed_by: Option<String>,
}

#[derive(sqlx::FromRow)]
struct Row {
    id: Uuid,
    reason: String,
    created_at: chrono::NaiveDateTime,
    created_by: Option<String>,
    completed_at: Option<chrono::NaiveDateTime>,
    completed_by: Option<String>,
}

/// Il motivo ripulito: da 1 a 1000 caratteri.
pub fn clean_reason(reason: &str) -> Result<String, AppError> {
    let reason = reason.trim();
    if reason.is_empty() || reason.chars().count() > MAX_REASON {
        return Err(AppError::DataReviewReasonInvalid);
    }
    Ok(reason.to_owned())
}

/// Le richieste della persona, la più recente prima.
pub async fn list(person: Uuid) -> Result<Vec<DataReview>, AppError> {
    // SQL: i nomi di chi l'ha chiesta e di chi l'ha confermata dalle persone degli account
    let rows: Vec<Row> = crate::sql::query(
        "select r.id, r.reason, r.created_at, r.completed_at,
                (select concat_ws(' ', p.first_name, p.last_name) from account a
                   join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
                  where a.tenant_id = r.tenant_id and a.id = r.created_by_account_id) as created_by,
                (select concat_ws(' ', p.first_name, p.last_name) from account a
                   join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
                  where a.tenant_id = r.tenant_id and a.id = r.completed_by_account_id) as completed_by
         from data_review_request r where r.person_id = $1
         order by r.created_at desc, r.id desc",
    )
    .bind(person)
    .all()
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| DataReview {
            id: r.id,
            reason: r.reason,
            created_at: r.created_at.and_utc(),
            created_by: r.created_by,
            completed_at: r.completed_at.map(|t| t.and_utc()),
            completed_by: r.completed_by,
        })
        .collect())
}

/// Le persone fra queste che nessuno può vedere nel portale: senza un account attivo o invitato,
/// e senza un tutore con account che oggi possa vederle e iscriverle (cioè cambiarne i dati).
pub async fn unreachable(ids: &[Uuid]) -> Result<Vec<Uuid>, AppError> {
    // SQL: le tutele valide oggi, come `portal::family`
    Ok(crate::sql::query(
        "select p.id from person p where p.id = any($1)
           and not exists (select 1 from account a where a.person_id = p.id and a.status <> 'disabled')
           and not exists (
             select 1 from guardianship g join account a on a.tenant_id = g.tenant_id and a.person_id = g.guardian_id
              where g.ward_id = p.id and g.can_view and g.can_enroll and a.status <> 'disabled'
                and g.valid_from <= (now() at time zone 'Europe/Rome')::date
                and (g.valid_to is null or g.valid_to >= (now() at time zone 'Europe/Rome')::date))",
    )
    .bind(ids)
    .all::<(Uuid,)>()
    .await?
    .into_iter()
    .map(|(id,)| id)
    .collect())
}

/// Apre la richiesta, o cambia il motivo di quella aperta. Restituisce l'id.
pub async fn open(person: Uuid, reason: &str) -> Result<Uuid, AppError> {
    // SQL: `on conflict` sull'indice parziale delle aperte
    Ok(crate::sql::query(
        "insert into data_review_request (person_id, reason) values ($1, $2)
         on conflict (tenant_id, person_id) where completed_at is null
         do update set reason = excluded.reason
         returning id",
    )
    .bind(person)
    .bind(reason)
    .scalar_one::<Uuid>()
    .await?)
}

/// Il motivo della richiesta aperta della persona, se c'è.
pub async fn open_reason(person: Uuid) -> Result<Option<String>, AppError> {
    Ok(crate::sql::query(
        "select reason from data_review_request where person_id = $1 and completed_at is null",
    )
    .bind(person)
    .optional::<(String,)>()
    .await?
    .map(|(r,)| r))
}

/// Toglie la richiesta aperta della persona (l'annullo di una modifica in massa).
pub async fn drop_open(person: Uuid) -> Result<(), AppError> {
    crate::sql::query(
        "delete from data_review_request where person_id = $1 and completed_at is null",
    )
    .bind(person)
    .exec()
    .await?;
    Ok(())
}

/// Chiude le richieste aperte della persona: le ha confermate l'account.
pub async fn complete(person: Uuid, account: Uuid) -> Result<(), AppError> {
    crate::sql::query(
        "update data_review_request
            set completed_at = (now() at time zone 'utc'), completed_by_account_id = $2
          where person_id = $1 and completed_at is null",
    )
    .bind(person)
    .bind(account)
    .exec()
    .await?;
    Ok(())
}

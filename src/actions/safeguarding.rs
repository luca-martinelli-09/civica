//! Safeguarding (analisi M11, D.Lgs. 39/2021 art. 16): il responsabile della protezione di ogni
//! entità, il codice di condotta a versioni con l'accettazione di staff e tesserati (e l'elenco
//! di chi manca), le segnalazioni riservate. Una segnalazione la legge solo il responsabile in
//! carica, nemmeno l'amministratore: il testo è cifrato con la chiave dell'ente, ogni lettura va
//! nell'audit, e quella anonima non conserva né la persona né l'account di chi scrive.

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use laravel::model::create;

use crate::error::AppError;
use crate::models::{self, SafeguardingOfficer as Appointed};
use crate::support::time::to_naive;

pub(crate) const REPORT_CONTEXT: &str = "safeguarding_report.body";

#[derive(Clone, Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct ConductCode {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    pub version: i32,
    pub title: String,
    pub body: String,
    pub published_on: NaiveDate,
    pub renew_months: Option<i32>,
}

/// Il responsabile in carica dell'entità, con la persona.
pub(crate) async fn officer_of(entity: Uuid) -> laravel::Result<Option<Appointed>> {
    Appointed::query()
        .filter(Appointed::legal_entity_id.eq(entity) & Appointed::valid_to.is_null())
        .with(Appointed::person)
        .first()
        .await
}

impl From<models::ConductCode> for ConductCode {
    fn from(c: models::ConductCode) -> Self {
        ConductCode {
            id: c.id,
            legal_entity_id: c.legal_entity_id,
            version: c.version,
            title: c.title,
            body: c.body,
            published_on: to_naive(c.published_on),
            renew_months: c.renew_months,
        }
    }
}

pub(crate) async fn latest_code(entity: Uuid) -> laravel::Result<Option<ConductCode>> {
    use models::ConductCode as Code;
    Ok(Code::query()
        .filter(Code::legal_entity_id.eq(entity))
        .order_by(Code::version.desc())
        .first()
        .await?
        .map(ConductCode::from))
}

/// Chi deve accettare il codice dell'entità: lo staff con un incarico in corso in una sua
/// sezione e i tesserati in corso. `$1` è l'entità.
pub(crate) const REQUIRED: &str = "select x.person_id, array_agg(distinct x.reason order by x.reason) as reasons
     from (select g.person_id, 'staff' as reason from engagement g
           join section u on u.tenant_id = g.tenant_id and u.id = g.section_id
           where u.legal_entity_id = $1 and g.valid_from <= (now() at time zone 'Europe/Rome')::date
             and (g.valid_to is null or g.valid_to >= (now() at time zone 'Europe/Rome')::date)
           union all
           select m.person_id, 'member' from membership m where m.legal_entity_id = $1 and m.ended_on is null and m.person_id is not null) x
     group by x.person_id";

/// Accettazione valida della versione in vigore: `$2` è il codice, la persona viene dalla query.
pub(crate) const ACCEPTED: &str = "exists (select 1 from conduct_acceptance a join conduct_code c on c.tenant_id = a.tenant_id and c.id = a.conduct_code_id
        where a.conduct_code_id = $2 and a.person_id = r.person_id
          and (c.renew_months is null or a.accepted_at >= now() - make_interval(months => c.renew_months)))";

pub(crate) async fn accept(
    code: Uuid,
    person: Uuid,
    channel: &str,
    account: Uuid,
) -> Result<(), AppError> {
    // un codice (o una persona) che non c'è: la chiave esterna lo rifiuta
    create!(models::ConductAcceptance {
        conduct_code_id: code,
        person_id: person,
        channel,
        recorded_by_account_id: account,
    })
    .await
    .map_err(|e| match laravel::db::is_foreign_key_violation(&e) {
        true => AppError::NotFound,
        false => e.into(),
    })?;
    Ok(())
}

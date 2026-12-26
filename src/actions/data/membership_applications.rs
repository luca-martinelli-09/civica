//! Le query di `http::handlers::membership_applications`.

use chrono::{DateTime, NaiveDate, Utc};
use laravel::db::{self, col};
use serde::Serialize;
use uuid::Uuid;

use crate::actions::signatures::DocumentSignatures;
use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Application {
    pub id: Uuid,
    pub legal_entity_id: Uuid,
    /// Chi chiede: la persona, o l'ente (`organization_id`) col suo rappresentante.
    pub party_id: Uuid,
    pub person_id: Option<Uuid>,
    pub organization_id: Option<Uuid>,
    /// Nome della persona o dell'ente.
    pub name: String,
    pub first_name: Option<String>,
    pub last_name: Option<String>,
    pub representative_person_id: Option<Uuid>,
    pub representative_name: Option<String>,
    pub membership_type_id: Option<Uuid>,
    pub type_name: Option<String>,
    /// `board_resolution`, `on_payment_with_ratification`, `delegated`.
    pub admission_mode: Option<String>,
    pub category: Option<String>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub submitted_at: DateTime<Utc>,
    /// `pending`, `approved`, `rejected`, `withdrawn`.
    pub status: String,
    pub decided_on: Option<NaiveDate>,
    pub decision_ref: Option<String>,
    pub rejection_reason: Option<String>,
    /// `desk`, `paper` o `online`.
    pub channel: String,
    /// Regola delle firme del tipo di tessera, se chi chiede è minorenne.
    #[serde(skip)]
    pub signature_rule: Option<String>,
    /// Firme dei tutori di un minore: senza quelle che il tipo chiede la domanda non si approva.
    #[sqlx(skip)]
    pub signatures: DocumentSignatures,
}

const APPLICATION_SELECT: &str = "select a.id, a.legal_entity_id, a.party_id, a.person_id, a.organization_id,
        coalesce(nullif(concat_ws(' ', p.first_name, p.last_name), ''), o.name) as name, p.first_name, p.last_name,
        a.representative_person_id, nullif(concat_ws(' ', r.first_name, r.last_name), '') as representative_name,
        a.membership_type_id, coalesce(t.name_i18n ->> $1, t.name_i18n ->> 'it') as type_name,
        t.admission_mode, a.category, a.submitted_at, a.status, a.decided_on, a.decision_ref, a.rejection_reason, a.channel,
        case when p.birth_date > (now() at time zone 'Europe/Rome')::date - interval '18 years'
               or (p.birth_date is null and exists (select 1 from guardianship g where g.ward_id = p.id and g.valid_to is null))
             then t.guardian_signature_rule end as signature_rule
     from membership_application a
     left join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
     left join organization o on o.tenant_id = a.tenant_id and o.id = a.organization_id
     left join person r on r.tenant_id = a.tenant_id and r.id = a.representative_person_id
     left join membership_type t on t.tenant_id = a.tenant_id and t.id = a.membership_type_id";

/// Le domande con lo stato dato (assente = in attesa), dalla più vecchia, col nome del tipo nella
/// lingua data; le firme restano da leggere.
pub async fn list(locale: &str, status: Option<String>) -> laravel::Result<Vec<Application>> {
    // SQL: join con persona e tipo (nome nella lingua), righe coi tipi chrono del contratto
    crate::sql::query_built(&format!(
        "{APPLICATION_SELECT} where a.status = coalesce($2, 'pending') order by a.submitted_at"
    ))
    .bind(locale)
    .bind(status)
    .all()
    .await
}

/// L'entità giuridica di un tipo di tessera attivo, se c'è.
pub async fn active_type_entity(type_id: Uuid) -> laravel::Result<Option<Uuid>> {
    db::table("membership_type")
        .filter(col("id").eq(type_id) & col("active").eq(true))
        .value("legal_entity_id")
        .await
}

/// La regola delle firme del tipo di tessera, solo se la persona è minorenne: senza data di nascita
/// lo è chi ha un tutore.
pub async fn signature_rule(type_id: Uuid, ward: Uuid) -> laravel::Result<Option<String>> {
    // SQL: la regola vale solo per un minorenne (età dal database, come per i documenti)
    crate::sql::query(
        "select t.guardian_signature_rule from membership_type t, person p
         where t.id = $1 and p.id = $2 
           and (p.birth_date > (now() at time zone 'Europe/Rome')::date - interval '18 years'
                or (p.birth_date is null and exists (select 1 from guardianship g where g.ward_id = p.id and g.valid_to is null)))",
    )
    .bind(type_id)
    .bind(ward)
    .scalar_optional()
    .await
}

/// La modalità d'ammissione del tipo di tessera, se c'è.
pub async fn admission_mode(type_id: Uuid) -> laravel::Result<Option<String>> {
    db::table("membership_type")
        .filter(col("id").eq(type_id))
        .value("admission_mode")
        .await
}

/// La durata del tipo di tessera: tipo di periodo, mesi, giorni (0), inizio fisso e giorno di
/// rinnovo.
pub async fn type_duration(
    type_id: Uuid,
) -> laravel::Result<(String, i32, i32, Option<String>, Option<String>)> {
    // SQL: durata del tipo di tessera, con i giorni a 0
    crate::sql::query(
        "select period_kind, duration_months, 0, fixed_start, rollover_day from membership_type where id = $1",
    )
    .bind(type_id)
    .one()
    .await
}

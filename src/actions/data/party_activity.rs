//! Le query di `http::handlers::party_activity`.

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{Map, Value};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Una voce del registro.
#[derive(sqlx::FromRow)]
pub struct Row {
    pub id: i64,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub at: DateTime<Utc>,
    pub author: Option<String>,
    pub by_operator: bool,
    pub action: String,
    pub entity: String,
    pub before: Option<sqlx::types::Json<Map<String, Value>>>,
    pub after: Option<sqlx::types::Json<Map<String, Value>>>,
}

/// Le voci del registro del soggetto e delle righe collegate, delle tabelle `entities`, prima di
/// `before`, fra i giorni `from` e `to`; `limit` al massimo, dalla più recente.
pub async fn entries(
    party: Uuid,
    entities: &[&str],
    before: Option<i64>,
    limit: i64,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
) -> laravel::Result<Vec<Row>> {
    // SQL: le righe collegate si riconoscono dalle tabelle vive e, per quelle eliminate, dalla
    // copia intera che l'audit tiene alla cancellazione; un `update` registra solo i campi cambiati
    // shortcut: i jsonb dell'audit si leggono senza indice, da rivedere se il registro cresce molto
    crate::sql::query(
        "with owned(entity, id) as (
             select 'contact_point', id from contact_point where party_id = $1
             union all select 'consent', id from consent where person_id = $1
             union all select 'membership', id from membership where party_id = $1
             union all select 'card', id from card where person_id = $1
             union all select 'charge', id from charge where party_id = $1
             union all select 'payment', id from payment where payer_party_id = $1
             union all select 'person_document', id from person_document where person_id = $1
             union all select 'enrollment', id from enrollment where person_id = $1
             union all select 'guardianship', id from guardianship where $1 in (guardian_id, ward_id)
             union all select 'person_relationship', id from person_relationship where person_id = $1
             union all select 'person_relationship_guardian_consent', c.id from person_relationship_guardian_consent c
              where c.guardian_id = $1 or c.relationship_id in (select id from person_relationship where person_id = $1)
             union all select 'person_note', id from person_note where party_id = $1
             union all select 'document_email', id from document_email where party_id = $1
             union all select l.entity, l.entity_id from audit_log l
              where l.action = 'delete' and l.entity <> all ('{person,organization}')
                and $1::text in (l.before ->> 'person_id', l.before ->> 'organization_id', l.before ->> 'payer_person_id',
                                 l.before ->> 'payer_organization_id', l.before ->> 'guardian_id', l.before ->> 'ward_id'))
         select l.id, l.at,
                (select p.first_name || ' ' || p.last_name from account a
                 join person p on p.tenant_id = a.tenant_id and p.id = a.person_id where a.id = l.account_id) as author,
                l.operator_id is not null as by_operator, l.action, l.entity, l.before, l.after
         from audit_log l
         where l.entity = any ($2)
           and l.action in ('create', 'update', 'delete', 'restore', 'merge', 'undo', 'purge')
           and ($3::bigint is null or l.id < $3)
           and ($5::date is null or ((l.at at time zone 'UTC') at time zone 'Europe/Rome')::date >= $5)
           and ($6::date is null or ((l.at at time zone 'UTC') at time zone 'Europe/Rome')::date <= $6)
           and ((l.entity in ('person', 'organization') and l.entity_id = $1)
                or (l.entity, l.entity_id) in (select entity, id from owned))
         order by l.id desc
         limit $4",
    )
    .bind(party)
    .bind(entities)
    .bind(before)
    .bind(limit)
    .bind(from)
    .bind(to)
    .all()
    .await
}

/// I nomi (nella lingua data) di ciò a cui puntano gli id, per id in testo.
pub async fn reference_names(
    ids: &[Uuid],
    locale: &str,
) -> laravel::Result<HashMap<String, String>> {
    // SQL: i nomi delle tabelle che le chiavi del registro possono puntare
    Ok(crate::sql::query(
        "select id::text, coalesce(name_i18n ->> $2, name_i18n ->> 'it', code) from membership_type where id = any($1)
         union all select id::text, code from season where id = any($1)
         union all select id::text, coalesce(name_i18n ->> $2, name_i18n ->> 'it', code) from section where id = any($1)
         union all select id::text, coalesce(name_i18n ->> $2, name_i18n ->> 'it', code) from offer where id = any($1)
         union all select id::text, name from affiliation_body where id = any($1)
         union all select id::text, coalesce(name_i18n ->> $2, name_i18n ->> 'it', code) from revenue_category where id = any($1)
         union all select id::text, name from cash_account where id = any($1)
         union all select id::text, coalesce(name_i18n ->> $2, name_i18n ->> 'it', code) from document_type where id = any($1)
         union all select id::text, display_name from party where id = any($1)
         union all select id::text, coalesce(name_i18n ->> $2, name_i18n ->> 'it', code) from space where id = any($1)",
    )
    .bind(ids)
    .bind(locale)
    .all::<(String, String)>()
    .await?
    .into_iter()
    .collect())
}

/// I campi personalizzati: chiave, etichetta nella lingua data, riservato.
pub async fn custom_fields(locale: &str) -> laravel::Result<Vec<(String, String, bool)>> {
    // SQL: etichette tradotte dal jsonb con ripiego sull'italiano
    crate::sql::query(
        "select key, coalesce(label_i18n ->> $1, label_i18n ->> 'it', key), privacy_class <> 'common'
         from custom_field_def",
    )
    .bind(locale)
    .all()
    .await
}

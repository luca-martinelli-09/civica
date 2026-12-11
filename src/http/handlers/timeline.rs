//! Cronologia della persona: note datate degli operatori e fatti registrati (eventi di dominio),
//! dalla più recente; le note fissate restano in cima.

use chrono::{DateTime, Utc};
use laravel::http::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::Visibility;
use crate::permissions::PERSON_READ;
use crate::sql::Fetch as _;

/// Il contatto registrato, per le voci `contact.logged`.
#[derive(Serialize, Deserialize, utoipa::ToSchema)]
pub struct TimelineContact {
    pub channel_label: String,
    pub subject: String,
    pub outcome: Option<String>,
}

/// Una voce della cronologia: una nota o un fatto (`event_type`, es. `person.updated`).
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TimelineItem {
    pub id: Uuid,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub at: DateTime<Utc>,
    /// Nome di chi ha scritto la nota o compiuto l'azione.
    pub author: Option<String>,
    /// Solo per i fatti.
    pub event_type: Option<String>,
    /// Solo per le note.
    pub body: Option<String>,
    pub visibility: Option<Visibility>,
    /// Ruolo che vede la nota, per `visibility = role`.
    pub role_id: Option<Uuid>,
    /// Il nome di quel ruolo.
    pub role_name: Option<String>,
    pub pinned: bool,
    /// La nota è dell'account corrente: la può modificare o togliere.
    pub mine: bool,
    /// Solo per i contatti (`event_type = contact.logged`).
    #[schema(value_type = Option<TimelineContact>)]
    pub contact: Option<sqlx::types::Json<TimelineContact>>,
}

/// Cronologia di una persona. Le note "solo l'autore" degli altri non compaiono. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/timeline", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<TimelineItem>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Vec<TimelineItem>>> {
    let person = person.id;
    current.require(PERSON_READ).await?;
    let author = |account: &str| {
        format!(
            "(select p.first_name || ' ' || p.last_name from account a
              join person p on p.tenant_id = a.tenant_id and p.id = a.person_id where a.id = {account})"
        )
    };
    // SQL: note e fatti in un `union all`, con nomi da sottoquery e condizioni sul jsonb
    let items = crate::sql::query_built(&format!(
        "select * from (
             select n.id, n.created_at as at, {} as author, null::text as event_type, n.body,
                    n.visibility, n.role_id,
                    (select coalesce(r.name_i18n ->> $3, r.name_i18n ->> 'it') from role r
                     where r.tenant_id = n.tenant_id and r.id = n.role_id) as role_name,
                    n.pinned, n.author_account_id is not distinct from $2 as mine,
                    null::jsonb as contact
             from person_note n
             where n.person_id = $1
               and (n.visibility = 'staff' or n.author_account_id = $2
                    or (n.visibility = 'role' and exists (
                        select 1 from role_assignment ra where ra.account_id = $2 and ra.role_id = n.role_id
                          and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to))))
             union all
             select e.id, e.occurred_at, {}, e.type, null, null, null, null, false, false, null
             from domain_event e
             where (e.subject_table = 'person' and e.subject_id = $1)
                or (e.subject_table = 'guardianship'
                    and $1::text in (e.payload ->> 'guardian_id', e.payload ->> 'ward_id'))
                or (e.subject_table = 'person_relationship' and e.payload ->> 'person_id' = $1::text)
             union all
             select l.id, case when l.contacted_on = (now() at time zone 'Europe/Rome')::date then l.created_at else (l.contacted_on::timestamp at time zone 'Europe/Rome') at time zone 'UTC' end,
                    -- chi ha fatto il contatto; chi l'ha scritto solo se manca (anonimizzato)
                    coalesce((select p.first_name || ' ' || p.last_name from person p
                              where p.tenant_id = l.tenant_id and p.id = l.by_person_id), {}),
                    'contact.logged', null, null, null, null, false, false,
                    jsonb_build_object('channel_label',
                        coalesce((select coalesce(i.label_i18n ->> $3, i.label_i18n ->> 'it')
                                  from option_item i join option_list ol on ol.tenant_id = i.tenant_id and ol.id = i.option_list_id
                                  where ol.code = 'contact_channels' and i.code = l.channel), l.channel),
                        'subject', l.subject, 'outcome', l.outcome)
             from contact_log_party s join contact_log l on l.tenant_id = s.tenant_id and l.id = s.contact_log_id
             where s.person_id = $1
         ) t
         order by pinned desc, at desc
         limit 200",
        author("n.author_account_id"),
        author("e.account_id"),
        author("l.created_by_account_id"),
    ))
    .bind(person)
    .bind(current.id)
    .bind(&current.tenant.default_locale)
    .all()
    .await?;
    Ok(Json(items))
}

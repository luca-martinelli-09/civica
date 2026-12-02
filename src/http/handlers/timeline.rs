//! Cronologia della persona: note datate degli operatori e fatti registrati (eventi di dominio),
//! dalla più recente; le note fissate restano in cima.

use chrono::{DateTime, Utc};
use laravel::http::Json;
use laravel::prelude::Params;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::models::Visibility;
use crate::permissions::PERSON_READ;
use crate::sql::Fetch as _;

/// Una voce della cronologia: una nota o un fatto (`event_type`, es. `person.updated`).
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct TimelineItem {
    pub id: Uuid,
    pub at: DateTime<Utc>,
    /// Nome di chi ha scritto la nota o compiuto l'azione.
    pub author: Option<String>,
    /// Solo per i fatti.
    pub event_type: Option<String>,
    /// Solo per le note.
    pub body: Option<String>,
    pub visibility: Option<Visibility>,
    /// Ruolo che vede la nota, per `visibility = role`.
    pub role_name: Option<String>,
    pub pinned: bool,
    /// La nota è dell'account corrente: la può modificare o togliere.
    pub mine: bool,
}

/// Cronologia di una persona. Le note "solo l'autore" degli altri non compaiono. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/timeline", tag = "persons", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Vec<TimelineItem>), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn index(
    current: CurrentAccount,
    Params(person): Params<Uuid>,
) -> laravel::Result<Json<Vec<TimelineItem>>> {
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
                    n.visibility,
                    (select coalesce(r.name_i18n ->> $3, r.name_i18n ->> 'it') from role r
                     where r.tenant_id = n.tenant_id and r.id = n.role_id) as role_name,
                    n.pinned, n.author_account_id is not distinct from $2 as mine
             from person_note n
             where n.person_id = $1
               and (n.visibility = 'staff' or n.author_account_id = $2
                    or (n.visibility = 'role' and exists (
                        select 1 from role_assignment ra where ra.account_id = $2 and ra.role_id = n.role_id
                          and current_date >= ra.valid_from and (ra.valid_to is null or current_date <= ra.valid_to))))
             union all
             select e.id, e.occurred_at, {}, e.type, null, null, null, false, false
             from domain_event e
             where (e.subject_table = 'person' and e.subject_id = $1)
                or (e.subject_table = 'guardianship'
                    and $1::text in (e.payload ->> 'guardian_id', e.payload ->> 'ward_id'))
                or (e.subject_table = 'person_relationship' and e.payload ->> 'person_id' = $1::text)
         ) t
         order by pinned desc, at desc
         limit 200",
        author("n.author_account_id"),
        author("e.account_id"),
    ))
    .bind(person)
    .bind(current.id)
    .bind(&current.tenant.default_locale)
    .all()
    .await?;
    Ok(Json(items))
}

//! Le query di `http::handlers::notes`.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::models::Visibility;
use crate::sql::Fetch as _;

/// Una nota, come la vede l'account corrente.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct NoteItem {
    pub id: Uuid,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    pub edited: bool,
    /// Chi l'ha scritta.
    pub author: Option<String>,
    pub body: String,
    pub visibility: Visibility,
    pub role_id: Option<Uuid>,
    /// Il nome del ruolo che la vede, per `visibility = role`.
    pub role_name: Option<String>,
    pub pinned: bool,
    /// L'ha scritta l'account corrente.
    pub mine: bool,
    /// L'account corrente la può modificare o togliere (autore, o amministratore).
    pub can_edit: bool,
}

/// Le note che l'account vede, dove `column` (`n.party_id`, `n.booking_id`) è `subject`; `admin`
/// può modificarle tutte.
pub async fn visible(
    column: &str,
    subject: Uuid,
    account: Uuid,
    locale: &str,
    admin: bool,
) -> laravel::Result<Vec<NoteItem>> {
    let mine_or_admin = |mine: &str| format!("({mine} or $4)");
    // SQL: visibilità per ruolo valido oggi, nome dell'autore e del ruolo da sottoquery
    crate::sql::query_built(&format!(
        "select n.id, n.created_at, n.updated_at is not null as edited,
                (select p.first_name || ' ' || p.last_name from account a
                 join person p on p.tenant_id = a.tenant_id and p.id = a.person_id where a.id = n.author_account_id) as author,
                n.body, n.visibility, n.role_id,
                (select coalesce(r.name_i18n ->> $3, r.name_i18n ->> 'it') from role r
                 where r.tenant_id = n.tenant_id and r.id = n.role_id) as role_name,
                n.pinned, n.author_account_id is not distinct from $2 as mine,
                {} as can_edit
         from person_note n
         where {column} = $1
           and (n.visibility = 'staff' or n.author_account_id = $2
                or (n.visibility = 'role' and exists (
                    select 1 from role_assignment ra where ra.account_id = $2 and ra.role_id = n.role_id
                      and (now() at time zone 'Europe/Rome')::date >= ra.valid_from
                      and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to))))
         order by n.pinned desc, n.created_at desc
         limit 500",
        mine_or_admin("n.author_account_id is not distinct from $2"),
    ))
    .bind(subject)
    .bind(account)
    .bind(locale)
    .bind(admin)
    .all()
    .await
}

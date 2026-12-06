//! Account e ruoli di una persona.

use chrono::NaiveDate;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::error::ErrorBody;
use crate::http::handlers::roles::{NAME, SCOPE_NAME};
use crate::models;
use crate::sql::Fetch as _;

#[derive(Serialize, utoipa::ToSchema)]
pub struct AccountInfo {
    pub id: Uuid,
    pub email: String,
    /// `invited`, `active`, `disabled`.
    pub status: String,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct Assignment {
    pub id: Uuid,
    pub role_id: Uuid,
    pub role_name: String,
    /// La sezione o il gruppo, per i ruoli limitati a una sezione o a un gruppo.
    pub scope_name: Option<String>,
    pub valid_from: NaiveDate,
    pub valid_to: Option<NaiveDate>,
    pub note: Option<String>,
    /// Vale oggi.
    pub active: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Access {
    pub account: Option<AccountInfo>,
    pub assignments: Vec<Assignment>,
}

/// Account e ruoli di una persona. Permesso `person.read`.
#[utoipa::path(get, path = "/persons/{person}/access", tag = "roles", params(("person" = Uuid, Path)),
    security(("session" = [])),
    responses((status = 200, body = Access), (status = 403, body = ErrorBody, description = "`auth.forbidden`")))]
pub async fn show(
    current: CurrentAccount,
    person: crate::models::Person,
) -> laravel::Result<Json<Access>> {
    let person = person.id;
    current
        .authorize(models::PersonPolicy::view_any, ())
        .await?;
    let account = models::Account::query()
        .filter(models::Account::person_id.eq(person))
        .first()
        .await?
        .map(|a| AccountInfo {
            id: a.id,
            email: a.email,
            status: a.status,
        });
    // SQL: nomi del ruolo e dell'ambito dai jsonb i18n, date nel contratto
    let assignments = match &account {
        Some(a) => crate::sql::query_built(&format!(
            "select ra.id, ra.role_id,
                    (select {NAME} from role r where r.tenant_id = ra.tenant_id and r.id = ra.role_id) as role_name,
                    {SCOPE_NAME} as scope_name, ra.valid_from, ra.valid_to, ra.note,
                    (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to) as active
             from role_assignment ra where ra.account_id = $2
             order by 8 desc, ra.valid_from desc"
        ))
        .bind(&current.tenant.default_locale)
        .bind(a.id).all()
        .await?,
        None => vec![],
    };
    Ok(Json(Access {
        account,
        assignments,
    }))
}

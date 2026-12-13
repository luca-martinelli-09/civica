//! Le query di `http::handlers::person_access`.

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::actions::data::roles::{NAME, SCOPE_NAME};
use crate::sql::Fetch as _;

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

/// Le assegnazioni dei ruoli di un account, prima quelle in corso, dalla più recente.
pub async fn assignments(locale: &str, account: Uuid) -> laravel::Result<Vec<Assignment>> {
    // SQL: nomi del ruolo e dell'ambito dai jsonb i18n, date nel contratto
    crate::sql::query_built(&format!(
        "select ra.id, ra.role_id,
                (select {NAME} from role r where r.tenant_id = ra.tenant_id and r.id = ra.role_id) as role_name,
                {SCOPE_NAME} as scope_name, ra.valid_from, ra.valid_to, ra.note,
                (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to) as active
         from role_assignment ra where ra.account_id = $2
         order by 8 desc, ra.valid_from desc"
    ))
    .bind(locale)
    .bind(account).all()
    .await
}

//! I tipi di pratica, coi loro stati; i predefiniti nascono con l'ente (`actions::tenant_defaults`).

use crate::sql::Fetch as _;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::models::PracticePolicy;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PracticeType {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    #[sqlx(json)]
    pub states: Vec<String>,
    pub public_grant: bool,
}

/// I tipi di pratica. Permesso `practice.manage`.
#[utoipa::path(get, path = "/practice-types", tag = "practices", security(("session" = [])),
    responses((status = 200, body = Vec<PracticeType>)))]
pub async fn index(current: CurrentAccount) -> laravel::Result<Json<Vec<PracticeType>>> {
    current.authorize(PracticePolicy::manage, ()).await?;
    // SQL: gli stati sono un jsonb, che il query builder non legge in un `Vec`
    let rows = crate::sql::query(
        "select id, code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, states, public_grant
         from practice_type order by public_grant, code",
    )
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(rows))
}

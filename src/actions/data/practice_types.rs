//! Le query di `http::handlers::practice_types`.

use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PracticeType {
    pub id: Uuid,
    pub code: String,
    pub name: String,
    #[sqlx(json)]
    pub states: Vec<String>,
    pub public_grant: bool,
}

/// I tipi di pratica, coi nomi nella lingua data.
pub async fn list(locale: &str) -> laravel::Result<Vec<PracticeType>> {
    // SQL: gli stati sono un jsonb, che il query builder non legge in un `Vec`
    crate::sql::query(
        "select id, code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, states, public_grant
         from practice_type order by public_grant, code",
    )
    .bind(locale).all()
    .await
}

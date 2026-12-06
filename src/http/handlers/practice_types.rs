//! I tipi di pratica, coi loro stati; i predefiniti si creano alla prima occorrenza.

use crate::sql::Fetch as _;
use laravel::http::Json;
use laravel::prelude::Authorizable as _;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::auth::CurrentAccount;
use crate::models::PracticePolicy;

/// I tipi predefiniti, creati alla prima occorrenza: codice, nome, stati, contributo pubblico.
const DEFAULTS: &[(&str, &str, &str, &[&str], bool)] = &[
    (
        "service",
        "Servizio a terzi",
        "Service for third parties",
        &["requested", "confirmed", "done", "paid"],
        false,
    ),
    (
        "sponsorship",
        "Sponsorizzazione",
        "Sponsorship",
        &["proposed", "signed", "paid"],
        false,
    ),
    (
        "patronage",
        "Patrocinio",
        "Patronage",
        &["requested", "granted", "denied"],
        false,
    ),
    (
        "public_grant",
        "Contributo pubblico",
        "Public grant",
        &["applied", "granted", "paid", "reported"],
        true,
    ),
];

async fn ensure_types() -> laravel::Result<()> {
    for (code, it, en, states, grant) in DEFAULTS {
        // SQL: gli stati sono un jsonb, che il query builder non lega
        crate::sql::query(
            "insert into practice_type (code, name_i18n, states, public_grant) values ($1, $2, $3, $4)
             on conflict (tenant_id, code) do nothing",
        )
        .bind(code)
        .bind(json!({"it": it, "en": en}))
        .bind(json!(states))
        .bind(grant).exec()
        .await?;
    }
    Ok(())
}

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
    ensure_types().await?;
    // SQL: gli stati sono un jsonb, che il query builder non legge in un `Vec`
    let rows = crate::sql::query(
        "select id, code, coalesce(name_i18n ->> $1, name_i18n ->> 'it') as name, states, public_grant
         from practice_type order by public_grant, code",
    )
    .bind(&current.tenant.default_locale).all()
    .await?;
    Ok(Json(rows))
}

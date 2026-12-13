//! Le query di `http::handlers::platform_profile`.

use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OperatorSessionRow {
    pub id: Uuid,
    /// `setup`, `challenge`, `active`.
    pub stage: String,
    pub ip: Option<String>,
    pub user_agent: Option<String>,
    /// La sessione di questa richiesta.
    pub current: bool,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub expires_at: DateTime<Utc>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct OperatorProfile {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub two_factor: bool,
    /// Codici di recupero ancora da usare.
    pub recovery_codes_left: i32,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub last_login_at: Option<DateTime<Utc>>,
    #[sqlx(skip)]
    pub sessions: Vec<OperatorSessionRow>,
}

/// Il profilo dell'operatore, con le sessioni ancora aperte (`session_id` è quella corrente).
pub async fn profile(operator_id: Uuid, session_id: Uuid) -> laravel::Result<OperatorProfile> {
    // SQL: la verifica e i codici rimasti calcolati, le date chrono del contratto
    let mut profile: OperatorProfile = crate::sql::query(
        "select id, name, email, totp_confirmed_at is not null as two_factor,
                jsonb_array_length(recovery_code_hashes) as recovery_codes_left, last_login_at
         from platform.operator where id = $1",
    )
    .bind(operator_id)
    .one()
    .await?;
    profile.sessions = crate::sql::query(
        "select id, stage, ip, user_agent, id = $2 as current, created_at, expires_at
         from platform.operator_session where operator_id = $1 and expires_at > now()
         order by created_at desc",
    )
    .bind(operator_id)
    .bind(session_id)
    .all()
    .await?;
    Ok(profile)
}

/// L'hash della password dell'operatore, se ne ha una.
pub async fn password_hash(operator_id: Uuid) -> laravel::Result<Option<String>> {
    Ok(db::table("platform.operator")
        .filter(col("id").eq(operator_id))
        .value("password_hash")
        .await?
        .flatten())
}

/// Salva il nuovo hash della password dell'operatore.
pub async fn set_password(operator_id: Uuid, hash: &str) -> laravel::Result<()> {
    db::table("platform.operator")
        .filter(col("id").eq(operator_id))
        .update(values! { password_hash: hash })
        .await?;
    Ok(())
}

/// Chiude le sessioni dell'operatore tranne `session_id`; dice quante ne ha chiuse.
pub async fn close_other_sessions(operator_id: Uuid, session_id: Uuid) -> laravel::Result<u64> {
    db::table("platform.operator_session")
        .filter(col("operator_id").eq(operator_id) & col("id").ne(session_id))
        .delete()
        .await
}

/// Sostituisce i codici di recupero dell'operatore con questi hash.
pub async fn set_recovery_codes(operator_id: Uuid, hashes: &[String]) -> laravel::Result<()> {
    // SQL: array jsonb dei codici, tabella della piattaforma
    crate::sql::query("update platform.operator set recovery_code_hashes = $2 where id = $1")
        .bind(operator_id)
        .bind(crate::sql::Jsonb(hashes))
        .exec()
        .await?;
    Ok(())
}

/// Chiude una sessione dell'operatore; dice quante righe ha tolto.
pub async fn close_session(id: Uuid, operator_id: Uuid) -> laravel::Result<u64> {
    db::table("platform.operator_session")
        .filter(col("id").eq(id) & col("operator_id").eq(operator_id))
        .delete()
        .await
}

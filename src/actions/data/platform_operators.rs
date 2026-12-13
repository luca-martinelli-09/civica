//! Le query di `http::handlers::platform_operators`.

use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use serde::Serialize;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct PlatformOperator {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    /// `invited` (non ha ancora scelto la password), `active`, `inactive`.
    pub status: String,
    /// Ha attivato la verifica in due passaggi.
    pub two_factor: bool,
    /// È l'operatore della richiesta.
    pub me: bool,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub last_login_at: Option<DateTime<Utc>>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub created_at: DateTime<Utc>,
}

/// Gli operatori non eliminati, per nome; `me` segna l'operatore dato.
pub async fn list(me: Uuid) -> laravel::Result<Vec<PlatformOperator>> {
    // SQL: lo stato calcolato, le date chrono del contratto
    crate::sql::query(
        "select id, name, email,
                case when not active then 'inactive' when password_hash is null then 'invited'
                     else 'active' end as status,
                totp_confirmed_at is not null as two_factor, id = $1 as me, last_login_at, created_at
         from platform.operator where deleted_at is null
         order by lower(name), id",
    )
    .bind(me)
    .all()
    .await
}

/// Se l'email è già di un operatore (escluso `except`).
pub async fn email_taken(email: &str, except: Option<Uuid>) -> laravel::Result<bool> {
    db::table("platform.operator")
        .filter(col("email").eq(email))
        .filter(except.map(|id| col("id").ne(id)))
        .exists()
        .await
}

/// Sostituisce gli inviti dell'operatore con uno nuovo (come hash), valido `hours` ore.
pub async fn replace_invite(
    operator: Uuid,
    token_hash: Vec<u8>,
    hours: i32,
) -> laravel::Result<()> {
    db::table("platform.operator_invite")
        .filter(col("operator_id").eq(operator))
        .delete()
        .await?;
    db::table("platform.operator_invite")
        .insert(values! {
            operator_id: operator,
            token_hash: token_hash,
            expires_at: db::raw!("now() + make_interval(hours => {hours}::int)"),
        })
        .await?;
    Ok(())
}

/// Nome, email e se è ancora solo invitato (senza password) dell'operatore non eliminato.
pub async fn invite_target(id: Uuid) -> laravel::Result<Option<(String, String, bool)>> {
    db::table("platform.operator")
        .select((
            "name",
            "email",
            db::raw!("password_hash is null").alias("invited"),
        ))
        .filter(col("id").eq(id) & col("deleted_at").is_null())
        .first()
        .await
}

/// Aggiunge un operatore invitato; dà il suo id.
pub async fn insert(email: &str, name: &str) -> laravel::Result<Uuid> {
    // SQL: tabella della piattaforma senza modello, `insert … returning`
    crate::sql::query("insert into platform.operator (email, name) values ($1, $2) returning id")
        .bind(email)
        .bind(name)
        .scalar_one()
        .await
}

/// Nome ed email dell'operatore non eliminato.
pub async fn name_and_email(id: Uuid) -> laravel::Result<Option<(String, String)>> {
    db::table("platform.operator")
        .select(["name", "email"])
        .filter(col("id").eq(id) & col("deleted_at").is_null())
        .first()
        .await
}

/// Cambia nome ed email dell'operatore.
pub async fn set_name_and_email(id: Uuid, name: &str, email: &str) -> laravel::Result<()> {
    db::table("platform.operator")
        .filter(col("id").eq(id))
        .update(values! { name: name, email: email })
        .await?;
    Ok(())
}

/// Chiude tutte le sessioni dell'operatore.
pub(crate) async fn close_sessions(id: Uuid) -> laravel::Result<u64> {
    db::table("platform.operator_session")
        .filter(col("operator_id").eq(id))
        .delete()
        .await
}

/// Attiva o disattiva l'operatore non eliminato; dice se l'ha trovato.
pub async fn set_active(id: Uuid, active: bool) -> laravel::Result<bool> {
    let done = db::table("platform.operator")
        .filter(col("id").eq(id) & col("deleted_at").is_null())
        .update(values! { active: active })
        .await?;
    Ok(done != 0)
}

/// Toglie la verifica in due passaggi all'operatore non eliminato; dice se l'ha trovato.
pub async fn clear_two_factor(id: Uuid) -> laravel::Result<bool> {
    // SQL: le colonne della verifica tutte insieme, solo su chi non è eliminato
    let done = crate::sql::query(
        "update platform.operator set totp_secret_enc = null, totp_confirmed_at = null,
                 totp_last_step = null, recovery_code_hashes = '[]'
             where id = $1 and deleted_at is null",
    )
    .bind(id)
    .exec()
    .await?;
    Ok(done != 0)
}

/// Elimina l'operatore (senza accesso, email liberata); dà l'email che aveva, `None` se non c'era.
pub async fn soft_delete(id: Uuid) -> laravel::Result<Option<String>> {
    // SQL: l'email cambia in una che non è di nessuno, nella stessa istruzione che la legge
    crate::sql::query(
        "update platform.operator o set deleted_at = (now() at time zone 'utc'), active = false,
                 email = o.id || '@eliminato.invalid', password_hash = null, totp_secret_enc = null,
                 totp_confirmed_at = null, totp_last_step = null, recovery_code_hashes = '[]'
             from platform.operator old
             where o.id = $1 and old.id = o.id and o.deleted_at is null
             returning old.email",
    )
    .bind(id)
    .scalar_optional()
    .await
}

/// Toglie gli inviti dell'operatore.
pub async fn delete_invites(id: Uuid) -> laravel::Result<()> {
    db::table("platform.operator_invite")
        .filter(col("operator_id").eq(id))
        .delete()
        .await?;
    Ok(())
}

/// Consuma l'invito valido con quel token (come hash); dà l'operatore, `None` se non vale.
pub async fn consume_invite(token_hash: Vec<u8>) -> laravel::Result<Option<Uuid>> {
    // SQL: `update … returning`: il token si consuma nella stessa istruzione che lo cerca
    crate::sql::query(
        "update platform.operator_invite set used_at = now()
             where token_hash = $1 and used_at is null and expires_at > now()
             returning operator_id",
    )
    .bind(token_hash)
    .scalar_optional()
    .await
}

/// Imposta la prima password dell'operatore attivo ancora senza; dà il nome, `None` se non va.
pub async fn set_first_password(id: Uuid, hash: &str) -> laravel::Result<Option<String>> {
    // SQL: `update … returning` del nome, solo se la password non c'è ancora
    crate::sql::query(
        "update platform.operator set password_hash = $2
             where id = $1 and password_hash is null and active and deleted_at is null
             returning name",
    )
    .bind(id)
    .bind(hash)
    .scalar_optional()
    .await
}

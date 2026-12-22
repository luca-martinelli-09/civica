//! Le query di `http::handlers::platform_passkeys` e dell'accesso alla console con una passkey.

use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::actions::data::passkeys::PasskeyInfo;
use crate::sql::Fetch as _;

/// Le passkey dell'operatore, dalla più recente.
pub async fn list(operator: Uuid) -> laravel::Result<Vec<PasskeyInfo>> {
    // SQL: tabella della piattaforma senza modello, le date chrono del contratto
    crate::sql::query(
        "select id, name, created_at, last_used_at from platform.operator_passkey
         where operator_id = $1 order by created_at desc, id",
    )
    .bind(operator)
    .all()
    .await
}

/// Gli identificativi delle credenziali già registrate dall'operatore.
pub async fn credential_ids(operator: Uuid) -> laravel::Result<Vec<Vec<u8>>> {
    db::table("platform.operator_passkey")
        .filter(col("operator_id").eq(operator))
        .pluck("credential_id")
        .await
}

/// Salva la passkey sull'operatore; `None` se la credenziale c'era già.
pub async fn insert(
    operator: Uuid,
    credential_id: Vec<u8>,
    credential: serde_json::Value,
    name: &str,
) -> laravel::Result<Option<PasskeyInfo>> {
    // SQL: `on conflict do nothing returning`: una credenziale già registrata non si aggiunge due volte
    crate::sql::query(
        "insert into platform.operator_passkey (operator_id, credential_id, credential, name)
         values ($1, $2, $3, $4)
         on conflict (credential_id) do nothing
         returning id, name, created_at, last_used_at",
    )
    .bind(operator)
    .bind(credential_id)
    .bind(credential)
    .bind(name)
    .optional()
    .await
}

/// Cambia il nome di una passkey dell'operatore; dice quante righe ha cambiato.
pub async fn rename(id: Uuid, operator: Uuid, name: &str) -> laravel::Result<u64> {
    db::table("platform.operator_passkey")
        .filter(col("id").eq(id) & col("operator_id").eq(operator))
        .update(values! { name: name })
        .await
}

/// Toglie una passkey dell'operatore; dice quante righe ha tolto.
pub async fn delete(id: Uuid, operator: Uuid) -> laravel::Result<u64> {
    db::table("platform.operator_passkey")
        .filter(col("id").eq(id) & col("operator_id").eq(operator))
        .delete()
        .await
}

/// Toglie tutte le passkey dell'operatore.
pub async fn delete_all(operator: Uuid) -> laravel::Result<u64> {
    db::table("platform.operator_passkey")
        .filter(col("operator_id").eq(operator))
        .delete()
        .await
}

/// La passkey (`id`, credenziale salvata) di un operatore attivo, dall'id della credenziale;
/// `None` se non c'è.
pub async fn find_active(
    credential_id: &[u8],
    operator: Uuid,
) -> laravel::Result<Option<(Uuid, serde_json::Value)>> {
    db::table("platform.operator_passkey as p")
        .join(
            "platform.operator as o",
            col("o.id").eq(col("p.operator_id")),
        )
        .select(["p.id", "p.credential"])
        .filter(
            col("p.credential_id").eq(credential_id)
                & col("p.operator_id").eq(operator)
                & col("o.active").eq(true),
        )
        .first()
        .await
}

/// Salva la credenziale aggiornata dall'accesso (contatore) e l'ora dell'uso.
pub async fn mark_used(id: Uuid, credential: serde_json::Value) -> laravel::Result<()> {
    db::table("platform.operator_passkey")
        .filter(col("id").eq(id))
        .update(values! {
            credential: credential,
            last_used_at: db::raw!("(now() at time zone 'utc')"),
        })
        .await?;
    Ok(())
}

/// Salva lo stato di una cerimonia (e toglie quelle scadute); `operator` manca all'accesso.
pub async fn insert_challenge(
    operator: Option<Uuid>,
    state: serde_json::Value,
) -> laravel::Result<Uuid> {
    db::table("platform.operator_passkey_challenge")
        .filter(db::raw!("expires_at < (now() at time zone 'utc')"))
        .delete()
        .await?;
    // SQL: tabella della piattaforma senza modello, `insert … returning`
    crate::sql::query(
        "insert into platform.operator_passkey_challenge (operator_id, state) values ($1, $2) returning id",
    )
    .bind(operator)
    .bind(state)
    .scalar_one()
    .await
}

/// Consuma lo stato di una cerimonia dell'operatore (o dell'accesso); `None` se non vale.
pub async fn consume_challenge(
    id: Uuid,
    operator: Option<Uuid>,
) -> laravel::Result<Option<serde_json::Value>> {
    // SQL: `delete … returning`: la sfida si consuma nella stessa istruzione che la legge
    crate::sql::query(
        "delete from platform.operator_passkey_challenge
         where id = $1 and operator_id is not distinct from $2
           and expires_at > (now() at time zone 'utc')
         returning state",
    )
    .bind(id)
    .bind(operator)
    .scalar_optional()
    .await
}

//! Le query di `http::handlers::notifications`.

use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::actions::notifications::PRIVATE_TEMPLATES;
use crate::sql::Fetch as _;

/// Una comunicazione ricevuta: id, modello, lingua, dati, accodata il, nuova.
pub type Received = (Uuid, String, String, serde_json::Value, DateTime<Utc>, bool);

/// Le comunicazioni email partite verso la persona (`$1`), senza quelle d'accesso.
fn filter() -> String {
    format!(
        "m.person_id = $1 and m.channel = 'email' and m.status in ('queued', 'sent')
         and m.template not like 'auth-%' and m.template <> all('{{{}}}')
         and not exists (select 1 from jsonb_object_keys(m.payload) k
                         where starts_with(k, '{}') and k <> 'secret_unsubscribe')",
        PRIVATE_TEMPLATES.join(","),
        crate::messages::SECRET_PREFIX
    )
}

/// Le ultime 30 comunicazioni ricevute dalla persona, nuove o no per l'account.
pub async fn recent(person_id: Uuid, account_id: Uuid) -> laravel::Result<Vec<Received>> {
    let filter = filter();
    // SQL: le chiavi del payload (`jsonb_object_keys`) e la lettura dell'account, date del contratto
    crate::sql::query_built(&format!(
        "select m.id, m.template, m.locale, m.payload, m.queued_at at time zone 'UTC',
                    m.queued_at > coalesce((select notifications_seen_at from account where id = $2), '-infinity')
             from message m where {filter} order by m.queued_at desc limit 30"
    ))
    .bind(person_id)
    .bind(account_id)
    .all()
    .await
}

/// Quante comunicazioni della persona sono nuove per l'account.
pub async fn unread(person_id: Uuid, account_id: Uuid) -> laravel::Result<i64> {
    let filter = filter();
    // SQL: lo stesso filtro, contato
    crate::sql::query_built(&format!(
        "select count(*) from message m where {filter}
           and m.queued_at > coalesce((select notifications_seen_at from account where id = $2), '-infinity')"
    ))
    .bind(person_id)
    .bind(account_id)
    .scalar_one()
    .await
}

/// Segna come viste tutte le comunicazioni ricevute fin qui dall'account.
pub async fn mark_seen(account_id: Uuid) -> laravel::Result<u64> {
    // l'ora del database, la stessa di `queued_at` con cui si confronta
    db::table("account")
        .filter(col("id").eq(account_id))
        .update(values! { notifications_seen_at: db::raw!("now()") })
        .await
}

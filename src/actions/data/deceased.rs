//! Le query di `http::handlers::deceased`.

use laravel::db::{self, col, values};
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Chiude a ieri (non prima dell'inizio) i ruoli aperti degli account della persona e ne
/// cancella le sessioni.
pub async fn close_accounts(person: Uuid) -> laravel::Result<()> {
    let accounts = db::table("account")
        .select(["id"])
        .filter(col("person_id").eq(person));
    db::table("role_assignment")
        .filter(col("account_id").is_in(accounts.clone()))
        .filter(db::raw!("valid_to is null or valid_to >= (now() at time zone 'Europe/Rome')::date"))
        .update(values! { valid_to: db::raw!("greatest((now() at time zone 'Europe/Rome')::date - 1, valid_from)") })
        .await?;
    db::table("sessions")
        .filter(col("user_id").is_in(accounts))
        .delete()
        .await?;
    Ok(())
}

/// L'operazione (testo dal payload) dell'ultimo decesso registrato della persona, se è ancora
/// deceduta.
pub async fn last_operation(person: Uuid) -> laravel::Result<Option<String>> {
    // SQL: l'operazione dal payload jsonb (`->>`) dell'ultimo evento di decesso
    crate::sql::query(
        "select e.payload ->> 'operation_id' from domain_event e join person p on p.id = e.subject_id
         where e.subject_table = 'person' and e.subject_id = $1 and e.type = 'person.deceased'
           and p.deceased_on is not null
         order by e.occurred_at desc limit 1",
    )
    .bind(person).scalar_optional()
    .await
}

/// Annulla le scritture dell'operazione.
pub async fn undo(operation: Uuid) -> laravel::Result<()> {
    // SQL: funzione del database che annulla le scritture dell'operazione
    crate::sql::query("select undo_operation($1)")
        .bind(operation)
        .exec()
        .await?;
    Ok(())
}

//! Le query di `http::handlers::sent_emails`.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::pagination::PageQuery;
use crate::sql::Fetch as _;

/// Una email del registro.
#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct SentEmailRow {
    pub id: Uuid,
    pub recipient: String,
    /// Il tipo, codice della notifica (`booking`, `document-email`…).
    pub template: String,
    /// Il tipo come lo legge l'ente.
    pub kind: String,
    pub subject: Option<String>,
    /// `queued`, `sent`, `failed`, `bounced`, `cancelled`, `skipped`.
    pub status: String,
    pub attempts: i32,
    pub person_id: Option<Uuid>,
    pub person_name: Option<String>,
    pub resent_from_id: Option<Uuid>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub queued_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub sent_at: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
pub struct Counted {
    #[sqlx(flatten)]
    pub row: SentEmailRow,
    pub total: i64,
}

const COLUMNS: &str = "m.id, m.recipient, m.template, '' as kind, m.subject, m.status, m.attempts,
    m.person_id, nullif(concat_ws(' ', p.first_name, p.last_name), '') as person_name,
    m.resent_from_id, m.queued_at, m.sent_at";

/// Una pagina delle email dell'ente, dalle più recenti, coi filtri facoltativi, e quante sono in
/// tutto.
pub async fn list(
    page: &PageQuery,
    status: Option<&str>,
    template: Option<&str>,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
    q: Option<&str>,
) -> laravel::Result<(Vec<Counted>, i64)> {
    // SQL: la persona in un join, filtri facoltativi, il giorno italiano e il conteggio a finestra
    page.fetch(
        |limit, offset| {
            crate::sql::query_built(&format!(
                "select {COLUMNS}, count(*) over () as total
                 from message m left join person p on p.tenant_id = m.tenant_id and p.id = m.person_id
                 where m.channel = 'email'
                   and ($1::text is null or m.status = $1)
                   and ($2::text is null or m.template = any(string_to_array($2, ',')))
                   and ($3::date is null or ((m.queued_at at time zone 'UTC') at time zone 'Europe/Rome')::date >= $3)
                   and ($4::date is null or ((m.queued_at at time zone 'UTC') at time zone 'Europe/Rome')::date <= $4)
                   and concat_ws(' ', m.recipient, m.subject, p.first_name, p.last_name) ilike all($5::text[])
                 order by m.queued_at desc, m.id desc
                 limit $6 offset $7"
            ))
            .bind(status)
            .bind(template)
            .bind(from)
            .bind(to)
            .bind(crate::actions::persons::search_words(q))
            .bind(limit)
            .bind(offset)
        },
        |r: &Counted| r.total,
    )
    .await
}

/// I tipi d'email presenti nel registro.
pub async fn templates() -> laravel::Result<Vec<(String,)>> {
    // SQL: i tipi presenti, per il filtro
    crate::sql::query(
        "select distinct template from message where channel = 'email' order by template",
    )
    .all()
    .await
}

// SQL: la riga del registro come nell'elenco, e i rinvii
fn rows_where(filter: &str, id: Uuid) -> crate::sql::Query {
    crate::sql::query_built(&format!(
        "select {COLUMNS}
         from message m left join person p on p.tenant_id = m.tenant_id and p.id = m.person_id
         where m.channel = 'email' and {filter} order by m.queued_at, m.id"
    ))
    .bind(id)
}

/// La riga del registro di un'email.
pub async fn row(id: Uuid) -> laravel::Result<SentEmailRow> {
    rows_where("m.id = $1", id).one().await
}

/// I rinvii fatti da un'email.
pub async fn resends(id: Uuid) -> laravel::Result<Vec<SentEmailRow>> {
    rows_where("m.resent_from_id = $1", id).all().await
}

/// Chi ha chiesto a mano l'ultimo tentativo o il rinvio, se qualcuno.
pub async fn sent_by(id: Uuid) -> laravel::Result<Option<String>> {
    // SQL: chi l'ha chiesto a mano, dal suo account
    crate::sql::query(
        "select nullif(concat_ws(' ', p.first_name, p.last_name), '')
         from message m
         left join account a on a.tenant_id = m.tenant_id and a.id = m.sent_by_account_id
         left join person p on p.tenant_id = a.tenant_id and p.id = a.person_id
         where m.id = $1",
    )
    .bind(id)
    .scalar_one()
    .await
}

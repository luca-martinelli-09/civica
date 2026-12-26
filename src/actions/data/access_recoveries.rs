//! Le query di `http::handlers::access_recoveries`, sulle tabelle della piattaforma e, dentro
//! `tenancy::run`, su quelle dell'ente.

use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::sql::Fetch as _;

#[laravel::input]
#[validate(anyone)]
#[derive(utoipa::ToSchema)]
pub struct AccessRecoveryInput {
    pub representative_name: String,
    pub representative_tax_code: String,
    /// L'operatore ha visto documento d'identità e atto di nomina.
    pub document_checked: bool,
    /// Il verbale della verifica (almeno 20 caratteri).
    pub minutes: String,
    pub new_admin_first_name: String,
    pub new_admin_last_name: String,
    pub new_admin_email: String,
    /// Giorni d'attesa prima dell'invito, almeno 3 (predefiniti 7).
    pub wait_days: Option<i32>,
}

#[derive(Serialize, sqlx::FromRow, utoipa::ToSchema)]
pub struct AccessRecovery {
    pub id: Uuid,
    pub tenant_id: Uuid,
    pub tenant_name: String,
    pub representative_name: String,
    pub new_admin_email: String,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub opened_at: DateTime<Utc>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub wait_until: DateTime<Utc>,
    /// Vecchi amministratori avvisati.
    pub notified: i32,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub objected_at: Option<DateTime<Utc>>,
    #[sqlx(try_from = "crate::support::time::Instant")]
    pub completed_at: Option<DateTime<Utc>>,
}

/// La pratica letta per concluderla: ente, nome, cognome ed email del nuovo amministratore, fine
/// dell'attesa, opposizione e conclusione.
pub type Case = (
    Uuid,
    String,
    String,
    String,
    Timestamp,
    Option<Timestamp>,
    Option<Timestamp>,
);

/// I vecchi amministratori dell'ente: chi ha avuto il ruolo di sistema, anche scaduto (persona,
/// email, nome).
pub async fn former_admins() -> laravel::Result<Vec<(Uuid, String, String)>> {
    db::table("account as a")
        .join(
            "person as p",
            col("p.tenant_id").eq(col("a.tenant_id")) & col("p.id").eq(col("a.person_id")),
        )
        .join(
            "role_assignment as ra",
            col("ra.tenant_id").eq(col("a.tenant_id")) & col("ra.account_id").eq(col("a.id")),
        )
        .join(
            "role as r",
            col("r.tenant_id").eq(col("ra.tenant_id"))
                & col("r.id").eq(col("ra.role_id"))
                & col("r.is_system").eq(true)
                & col("r.key").eq("admin"),
        )
        .select(["p.id", "a.email", "p.first_name"])
        .filter(col("a.status").ne("disabled"))
        .distinct()
        .get()
        .await
}

/// Apre la pratica e la restituisce col nome dell'ente.
pub async fn open(
    tenant: Uuid,
    operator: Uuid,
    r: &AccessRecoveryInput,
    email: &str,
    wait: i32,
    notified: i32,
    objection_hash: &[u8],
) -> laravel::Result<AccessRecovery> {
    // SQL: `insert … returning` col nome dell'ente da una sottoquery e date chrono del contratto
    crate::sql::query(
        "insert into platform.access_recovery (tenant_id, operator_id, representative_name, representative_tax_code,
             document_checked, minutes, new_admin_first_name, new_admin_last_name, new_admin_email, wait_until,
             notified, objection_hash)
         values ($1, $2, $3, upper($4), true, $5, $6, $7, $8, now() + make_interval(days => $9), $10, $11)
         returning id, tenant_id, (select name from platform.tenant where id = tenant_id) as tenant_name,
                   representative_name, new_admin_email, opened_at, wait_until, notified, objected_at,
                   completed_at",
    )
    .bind(tenant)
    .bind(operator)
    .bind(r.representative_name.trim())
    .bind(r.representative_tax_code.trim())
    .bind(r.minutes.trim())
    .bind(r.new_admin_first_name.trim())
    .bind(r.new_admin_last_name.trim())
    .bind(email)
    .bind(wait)
    .bind(notified)
    .bind(objection_hash)
    .one()
    .await
}

/// Il registro dell'apertura della pratica.
pub async fn audit_open(operator: Uuid, recovery: Uuid, email: &str) -> laravel::Result<()> {
    db::table("audit_log")
        .insert(values! {
            operator_id: operator,
            action: "create",
            entity: "access_recovery",
            entity_id: recovery,
            after: json!({ "new_admin": email }),
        })
        .await?;
    Ok(())
}

/// Le ultime 100 pratiche, dalle più recenti.
pub async fn list() -> laravel::Result<Vec<AccessRecovery>> {
    // SQL: date chrono del contratto, col nome dell'ente
    crate::sql::query(
        "select r.id, r.tenant_id, t.name as tenant_name, r.representative_name, r.new_admin_email, r.opened_at,
                r.wait_until, r.notified, r.objected_at, r.completed_at
         from platform.access_recovery r join platform.tenant t on t.id = r.tenant_id
         order by r.opened_at desc limit 100",
    )
    .all()
    .await
}

/// La pratica da concludere, se esiste.
pub async fn case(id: Uuid) -> laravel::Result<Option<Case>> {
    db::table("platform.access_recovery")
        .select([
            "tenant_id",
            "new_admin_first_name",
            "new_admin_last_name",
            "new_admin_email",
            "wait_until",
            "objected_at",
            "completed_at",
        ])
        .filter(col("id").eq(id))
        .first()
        .await
}

/// La persona dell'account con questa email (senza distinzione di maiuscole), se c'è.
pub async fn person_of_email(email: &str) -> laravel::Result<Option<Uuid>> {
    db::table("account")
        .filter(db::raw!("lower(email) = {email}"))
        .value("person_id")
        .await
}

/// Dà all'account il ruolo di sistema `admin`, creandolo se manca.
pub async fn grant_admin(account: Uuid) -> laravel::Result<()> {
    db::table("role")
        .insert_or_ignore(values! {
            key: "admin",
            name_i18n: json!({ "it": "Amministratore", "en": "Administrator" }),
            is_system: true,
        })
        .await?;
    // SQL: `insert … select … where not exists`: il ruolo una volta sola, nella stessa istruzione
    crate::sql::query(
        "insert into role_assignment (account_id, role_id) select $1, id from role where key = 'admin'
         and not exists (select 1 from role_assignment ra join role r on r.id = ra.role_id
                         where ra.account_id = $1 and r.key = 'admin' and ra.valid_to is null)",
    )
    .bind(account)
    .exec()
    .await?;
    Ok(())
}

/// Segna la pratica conclusa dall'operatore; falso se nel frattempo qualcuno si è opposto o l'ha conclusa.
pub async fn mark_completed(id: Uuid, operator: Uuid) -> laravel::Result<bool> {
    let done = db::table("platform.access_recovery")
        .filter(col("id").eq(id) & col("objected_at").is_null() & col("completed_at").is_null())
        .update(values! { completed_at: db::raw!("now()"), completed_by_operator_id: operator })
        .await?;
    Ok(done > 0)
}

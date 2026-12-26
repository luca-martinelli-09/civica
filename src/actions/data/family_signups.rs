//! Le query della registrazione delle famiglie: l'impostazione e il flusso dell'ente, le informative
//! in vigore, i dati in attesa.

use chrono::{DateTime, Utc};
use laravel::db::{self, col, values};
use serde_json::Value;
use uuid::Uuid;

use crate::actions::signup_flow::SignupNotice;
use crate::sql::Fetch as _;

/// Accende o spegne la registrazione delle famiglie dell'ente.
pub async fn set_enabled(tenant: Uuid, enabled: bool) -> laravel::Result<()> {
    db::table("platform.tenant")
        .filter(col("id").eq(tenant))
        .update(values! { family_signup: enabled })
        .await?;
    Ok(())
}

/// Il flusso salvato dall'ente; `None` = quello predefinito.
pub async fn flow(tenant: Uuid) -> laravel::Result<Option<Value>> {
    let flow: Option<Option<Value>> = db::table("platform.tenant")
        .select(["family_signup_flow"])
        .filter(col("id").eq(tenant))
        .first()
        .await?;
    Ok(flow.flatten())
}

pub async fn set_flow(tenant: Uuid, flow: Option<Value>) -> laravel::Result<()> {
    db::table("platform.tenant")
        .filter(col("id").eq(tenant))
        .update(values! { family_signup_flow: flow })
        .await?;
    Ok(())
}

/// Il modulo della domanda di ammissione salvato dall'ente; `None` = quello predefinito.
pub async fn application_flow(tenant: Uuid) -> laravel::Result<Option<Value>> {
    let flow: Option<Option<Value>> = db::table("platform.tenant")
        .select(["membership_application_flow"])
        .filter(col("id").eq(tenant))
        .first()
        .await?;
    Ok(flow.flatten())
}

pub async fn set_application_flow(tenant: Uuid, flow: Option<Value>) -> laravel::Result<()> {
    db::table("platform.tenant")
        .filter(col("id").eq(tenant))
        .update(values! { membership_application_flow: flow })
        .await?;
    Ok(())
}

/// L'informativa in vigore di ogni entità e tipo, nella lingua dell'ente se c'è.
pub async fn notices(locale: &str) -> laravel::Result<Vec<SignupNotice>> {
    // SQL: `distinct on` per l'informativa di ogni entità e tipo
    crate::sql::query(
        "select * from (
             select distinct on (n.legal_entity_id, n.kind)
                    n.id, n.kind, n.title, n.body, n.version, e.name as entity_name
             from notice n join legal_entity e on e.tenant_id = n.tenant_id and e.id = n.legal_entity_id
             where n.published_at is not null and n.retired_at is null
             order by n.legal_entity_id, n.kind, (n.locale = $1) desc, (n.locale = 'it') desc, n.locale) v
         order by entity_name, id",
    )
    .bind(locale)
    .all()
    .await
}

/// Due registrazioni insieme con la stessa email nuova: la seconda aspetta la fine della prima, e ne
/// trova la scheda.
pub async fn lock_email(tenant: Uuid, email: &str) -> laravel::Result<()> {
    // SQL: lucchetto consultivo del database
    crate::sql::query("select pg_advisory_xact_lock(hashtext($1::text || lower($2)))")
        .bind(tenant)
        .bind(email)
        .exec()
        .await?;
    Ok(())
}

pub async fn keep(person: Uuid, payload: Vec<u8>) -> laravel::Result<()> {
    // SQL: upsert sulla persona, che rifà anche la data
    crate::sql::query(
        "insert into family_signup_request (person_id, payload_enc) values ($1, $2)
         on conflict (tenant_id, person_id) do update
             set payload_enc = excluded.payload_enc, created_at = excluded.created_at",
    )
    .bind(person)
    .bind(payload)
    .exec()
    .await?;
    Ok(())
}

/// I dati in attesa della persona e quando li ha inviati; restano in attesa.
pub async fn waiting(person: Uuid) -> laravel::Result<Option<(Vec<u8>, DateTime<Utc>)>> {
    // SQL: `at time zone`, per leggere l'istante in UTC
    crate::sql::query(
        "select payload_enc, created_at at time zone 'UTC' from family_signup_request where person_id = $1",
    )
    .bind(person)
    .optional()
    .await
}

/// I dati in attesa della persona e quando li ha inviati; escono dall'attesa.
pub async fn take(person: Uuid) -> laravel::Result<Option<(Vec<u8>, DateTime<Utc>)>> {
    // SQL: `delete … returning`
    crate::sql::query(
        "delete from family_signup_request where person_id = $1 returning payload_enc, created_at at time zone 'UTC'",
    )
    .bind(person)
    .optional()
    .await
}

/// L'ente conosce già la persona: ha dati anagrafici, una tessera, un'iscrizione o una tutela.
pub async fn known(person: Uuid) -> laravel::Result<bool> {
    // SQL: `exists` su più tabelle
    crate::sql::query(
        "select p.tax_code is not null or p.birth_date is not null
                or exists (select 1 from membership m where m.person_id = p.id)
                or exists (select 1 from enrollment e where e.person_id = p.id)
                or exists (select 1 from guardianship g where p.id in (g.guardian_id, g.ward_id))
         from person p where p.id = $1",
    )
    .bind(person)
    .scalar_one()
    .await
}

pub async fn expire(days: i32) -> laravel::Result<u64> {
    db::table("family_signup_request")
        .filter(db::raw!(
            "created_at < now() - make_interval(days => {days}::int)"
        ))
        .delete()
        .await
}

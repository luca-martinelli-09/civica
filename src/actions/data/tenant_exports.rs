//! Le query di `http::handlers::tenant_exports`.

use serde_json::Value;
use uuid::Uuid;

use crate::sql::Fetch as _;

/// Le righe della piattaforma che riguardano l'ente.
pub const PLATFORM: &[(&str, &str)] = &[(
    "platform_tenant_domain",
    "select to_jsonb(d) from platform.tenant_domain d where d.tenant_id = $1",
)];

/// Le tabelle dello schema `public` con la colonna `tenant_id`, in ordine di nome.
pub async fn tenant_tables() -> laravel::Result<Vec<String>> {
    // SQL: catalogo del database (`information_schema`, nomi `sql_identifier` portati a testo)
    crate::sql::query(
        "select c.table_name::text from information_schema.columns c
         join information_schema.tables t on t.table_schema = c.table_schema and t.table_name = c.table_name
         where c.table_schema = 'public' and c.column_name = 'tenant_id' and t.table_type = 'BASE TABLE'
         order by 1",
    ).scalar_all()
    .await
}

/// Le colonne della tabella, fra quelle da escludere, che non sono booleane.
pub async fn excluded_columns(table: &str, skip: &[String]) -> laravel::Result<Vec<String>> {
    // SQL: catalogo del database, come sopra
    crate::sql::query(
        "select column_name::text from information_schema.columns
         where table_schema = 'public' and table_name = $1 and column_name <> 'tenant_id'
           and (($1 = 'message' and column_name <> all($3)) or
                (data_type <> 'boolean' and (column_name = any($2) or column_name ~ '(_hash|_enc)$')))",
    )
    .bind(table)
    .bind(skip)
    .bind(crate::actions::gdpr::MESSAGE_METADATA.iter().map(|s| s.to_string()).collect::<Vec<_>>())
    .scalar_all()
    .await
}

/// Le righe di una tabella come jsonb, senza le colonne escluse né `tenant_id`; il nome della
/// tabella deve venire dal catalogo del database, mai dalla richiesta.
pub async fn table_rows(
    table: &str,
    cut: &[String],
    viewer: Uuid,
    hidden: &[&str],
) -> laravel::Result<Vec<Value>> {
    // l'audit copia le righe intere: anche lì non escono i segreti né le tabelle nascoste
    let (row, viewer, hidden) = if table == "audit_log" {
        (
            "to_jsonb(r) - $1::text[] - 'tenant_id'
             || case when r.entity = any($3) then jsonb_build_object('before', null, 'after', null)
                     else jsonb_build_object('before', r.before - $1::text[], 'after', r.after - $1::text[]) end",
            viewer,
            hidden,
        )
    } else {
        ("to_jsonb(r) - $1::text[] - 'tenant_id'", viewer, hidden)
    };
    // SQL: ogni riga come jsonb (`to_jsonb`) senza le colonne escluse
    crate::sql::query_built(&format!(
        "select {row} from public.\"{table}\" r where {} and $2::uuid is not null and $3::text[] is not null",
        visible(table, "$2")
    ))
    .bind(cut)
    .bind(viewer)
    .bind(hidden.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>())
    .scalar_all()
    .await
}

/// Le note riservate escono solo per chi le può leggere, come nella cronologia della persona.
pub fn visible(table: &str, viewer: &str) -> String {
    if table != "person_note" {
        return "true".into();
    }
    format!(
        "(r.visibility = 'staff' or r.author_account_id = {viewer}
          or (r.visibility = 'role' and exists (
              select 1 from role_assignment ra where ra.account_id = {viewer} and ra.role_id = r.role_id
                and (now() at time zone 'Europe/Rome')::date >= ra.valid_from
                and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to))))"
    )
}

/// Le tabelle con un permesso loro che chi esporta non ha: gli infortuni sono dati sanitari.
pub async fn hidden_tables(account: Uuid) -> laravel::Result<Vec<&'static str>> {
    let injuries = crate::permissions::has(account, crate::permissions::INJURY_MANAGE).await?;
    Ok(if injuries { vec![] } else { vec!["injury"] })
}

/// Le righe di una query di `PLATFORM` per l'ente.
pub async fn platform_rows(sql: &str, tenant: Uuid) -> laravel::Result<Vec<Value>> {
    // SQL: righe della piattaforma come jsonb (`to_jsonb`)
    crate::sql::query_built(sql).bind(tenant).scalar_all().await
}

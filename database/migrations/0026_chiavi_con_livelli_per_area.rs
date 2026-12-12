//! Chiavi dell'API con un livello per area (`actions::oauth::AREAS`), come il consenso MCP: con la
//! chiave si chiama anche l'API interna, come l'account che l'ha creata. Le chiavi di prima hanno
//! `levels` vuoto e i loro `scopes` di `/v1`, che valgono Lettura in `activities`
//! (`actions::api_keys::key_levels`); le nuove hanno `scopes` vuoto. Registro: l'azione `api_key`.
//! Si può rilanciare: la colonna si aggiunge se manca, i vincoli si ricreano uguali.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_column("api_key", "levels").await? {
        tx.schema()
            .alter("api_key", |table| {
                table.jsonb("levels").default(db::raw!("'{{}}'::jsonb"));
            })
            .await?;
    }
    // SQL: i valori dei livelli (jsonpath, che lo schema builder non fa), gli `scopes` ora anche
    // vuoti, e la nuova azione nel registro
    tx.query(
        "alter table api_key drop constraint if exists api_key_levels_check;
         alter table api_key add constraint api_key_levels_check check (
             jsonb_typeof(levels) = 'object'
             and not jsonb_path_exists(levels, '$.* ? (@ != \"none\" && @ != \"read\" && @ != \"write\")'));
         alter table api_key drop constraint if exists api_key_scopes_check;
         alter table api_key add constraint api_key_scopes_check check (
             jsonb_typeof(scopes) = 'array'
             and scopes <@ '[\"enrollments.read\", \"offers.read\"]'::jsonb);
         alter table audit_log drop constraint if exists audit_log_action_check;
         alter table audit_log add constraint audit_log_action_check check (
             action in ('create', 'update', 'delete', 'read', 'login', 'export', 'impersonate',
                        'restore', 'purge', 'merge', 'undo', 'mcp', 'api_key'));",
    )
    .unprepared()
    .await?;
    Ok(())
}

//! Chiavi dell'API pubblica con descrizione, scadenza e indirizzi ammessi; consenso MCP con un
//! livello per area (`actions::oauth::AREAS`) al posto del solo `read`/`write`. Le autorizzazioni
//! già date restano uguali: senza livelli, `read` vale lettura in ogni area, `write` scrittura.
//! Si può rilanciare: le colonne si aggiungono se mancano, i vincoli si ricreano uguali.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_column("api_key", "description").await? {
        tx.schema()
            .alter("api_key", |table| {
                table.text("description").nullable();
                table.timestamp("expires_at").nullable();
                // indirizzi IP o reti CIDR da cui la chiave vale; vuoto = da ovunque
                table.jsonb("allowed_ips").default(db::raw!("'[]'::jsonb"));
                table.check(
                    "api_key_allowed_ips_check",
                    db::raw!("jsonb_typeof(allowed_ips) = 'array'"),
                );
            })
            .await?;
    }

    // i livelli per area del consenso; vuoto nelle autorizzazioni date prima, che valgono col
    // loro `scope` in ogni area (`actions::oauth::GRANT_LEVELS`)
    if !tx.schema().has_column("oauth_grant", "levels").await? {
        tx.schema()
            .alter("oauth_grant", |table| {
                table.jsonb("levels").nullable();
            })
            .await?;
    }
    // SQL: ogni valore è `none`, `read` o `write` (jsonpath, che lo schema builder non fa)
    tx.query(
        "alter table oauth_grant drop constraint if exists oauth_grant_levels_check;
         alter table oauth_grant add constraint oauth_grant_levels_check check (
             jsonb_typeof(levels) = 'object'
             and not jsonb_path_exists(levels, '$.* ? (@ != \"none\" && @ != \"read\" && @ != \"write\")'));",
    )
    .unprepared()
    .await?;
    Ok(())
}

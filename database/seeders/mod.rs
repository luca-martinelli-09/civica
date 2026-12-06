//! I seeder di sviluppo (`db:seed <nome>`). Mai in produzione.
//!
//! `db:seed` apre una transazione sulla connessione predefinita, ma qui non la usa nessuno: ogni
//! ente si crea con la connessione `owner` fuori da quella transazione e si riempie nella sua, con
//! `tenancy::run` sulla connessione dell'applicazione (`seed::in_tenant`). Le scritture si possono
//! rieseguire: la seconda volta non aggiungono nulla.

use laravel::db::seeder;

use crate::sql::Fetch as _;
use crate::{examples, seed};

fn env(name: &str) -> laravel::Result<String> {
    std::env::var(name)
        .map_err(|_| laravel::Error::msg(format!("variabile d'ambiente {name} mancante")))
}

/// Gli enti di sviluppo ente-a ed ente-b con l'account di DEV_SEED_EMAIL / DEV_SEED_PASSWORD
/// (`db:seed dev --database owner`).
#[seeder]
pub async fn dev() -> laravel::Result<()> {
    let (email, password) = (env("DEV_SEED_EMAIL")?, env("DEV_SEED_PASSWORD")?);
    for slug in ["ente-a", "ente-b"] {
        seed::tenant_with_account(slug, &email, &password).await?;
        tracing::info!(slug, "ente di sviluppo pronto");
    }
    Ok(())
}

/// Enti d'esempio dei quattro profili, creati dall'API come li creerebbe la segreteria, con
/// l'account di sviluppo (`db:seed examples`).
#[seeder]
pub async fn examples() -> laravel::Result<()> {
    let app = laravel::resolve::<crate::routes::InProcess>()
        .await?
        .0
        .clone();
    let (email, password) = (env("DEV_SEED_EMAIL")?, env("DEV_SEED_PASSWORD")?);
    let domain = env("BASE_DOMAIN")?;
    for example in examples::EXAMPLES {
        let slug = example.0;
        // le richieste all'API girano sulla connessione dell'applicazione anche con `--database`
        let app_connection = laravel::config().database.default.clone();
        let built = laravel::db::using_connection(
            app_connection,
            examples::build(&app, &domain, example, &email, &password),
        )
        .await
        .map_err(laravel::Error::msg)?;
        // in sviluppo si entra con la sola password, come negli enti di sviluppo. Prima i dati
        // dell'ente (passano dalla RLS), poi il flag della piattaforma, che solo il proprietario
        // scrive: se il secondo passo fallisce il flag resta acceso e una nuova esecuzione ripara
        let (tenant, require_2fa): (uuid::Uuid, bool) = crate::sql::owner()?
            .query("select id, require_staff_2fa from platform.tenant where slug = $1")
            .bind(slug)
            .one()
            .await?;
        if built.is_none() && !require_2fa {
            tracing::info!(slug, "ente d'esempio già presente");
            continue;
        }
        seed::in_tenant(tenant, async || {
            crate::sql::query("update account set totp_secret_enc = null, totp_enabled_at = null")
                .exec()
                .await?;
            crate::sql::query("delete from recovery_code")
                .exec()
                .await?;
            Ok(())
        })
        .await?;
        crate::sql::owner()?
            .query("update platform.tenant set require_staff_2fa = false where id = $1")
            .bind(tenant)
            .exec()
            .await?;
        tracing::info!(slug, ?built, "ente d'esempio creato");
    }
    Ok(())
}

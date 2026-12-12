//! Verifica in due passaggi obbligatoria per gli operatori della console: segreto TOTP cifrato con
//! la chiave della piattaforma, conferma, ultimo intervallo usato (contro il riuso di un codice) e
//! codici di recupero solo come hash (`jsonb`, array di SHA-256 in esadecimale). La sessione della
//! console ha uno stadio: `setup` (deve attivarla), `challenge` (deve dare il codice), `active`.
//! Le sessioni aperte prima si chiudono: al prossimo accesso ogni operatore attiva la verifica.
//! Si può rilanciare: le colonne si aggiungono se mancano.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx
        .schema()
        .has_column("platform.operator", "totp_secret_enc")
        .await?
    {
        tx.schema()
            .alter("platform.operator", |table| {
                table.binary("totp_secret_enc").nullable();
                table.timestamp("totp_confirmed_at").nullable();
                table.big_integer("totp_last_step").nullable();
                table.jsonb("recovery_code_hashes").default("[]");
                table.check(
                    "operator_totp_confirmed_check",
                    db::raw!("totp_confirmed_at is null or totp_secret_enc is not null"),
                );
            })
            .await?;
    }
    if !tx
        .schema()
        .has_column("platform.operator_session", "stage")
        .await?
    {
        // SQL: via le sessioni di prima, che non hanno passato la verifica
        tx.query("delete from platform.operator_session")
            .statement()
            .await?;
        tx.schema()
            .alter("platform.operator_session", |table| {
                table.text("stage");
                table.check(
                    "operator_session_stage_check",
                    db::raw!("stage in ('setup', 'challenge', 'active')"),
                );
            })
            .await?;
    }
    // SQL: grant per colonna; `app_user` scrive la password (hash rifatto) e la verifica, cancella
    // le sessioni (uscita, passaggio da uno stadio all'altro)
    tx.query(
        "grant update (password_hash, totp_secret_enc, totp_confirmed_at, totp_last_step, recovery_code_hashes)
             on platform.operator to app_user;
         grant delete on platform.operator_session to app_user;",
    )
    .unprepared()
    .await?;
    Ok(())
}

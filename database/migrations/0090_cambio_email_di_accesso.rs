//! Cambio dell'email di accesso dal portale: il token `email_change` porta l'email nuova, che
//! diventa quella dell'account solo quando chi la riceve apre il link. Si può rilanciare.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: il vincolo dei tipi si ricrea con `email_change`; `if not exists` e `drop … if exists`
    // per poterla rilanciare
    tx.query(
        "alter table auth_token add column if not exists email text;
         alter table auth_token drop constraint if exists auth_token_purpose_check;
         alter table auth_token add constraint auth_token_purpose_check
             check (purpose in ('password_reset', 'magic_link', 'invite', 'login_2fa', 'handoff', 'email_change'));
         alter table auth_token drop constraint if exists auth_token_email_check;
         alter table auth_token add constraint auth_token_email_check
             check ((purpose = 'email_change') = (email is not null));",
    )
    .unprepared()
    .await?;
    Ok(())
}

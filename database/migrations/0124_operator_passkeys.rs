//! Le passkey degli operatori della console e le loro cerimonie in corso: come `account_passkey` e
//! `webauthn_challenge`, ma fuori dagli enti. Si può rilanciare.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("platform.operator_passkey").await? {
        tx.schema()
            .create("platform.operator_passkey", |table| {
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.uuid("operator_id");
                table.binary("credential_id");
                table.jsonb("credential");
                table.text("name");
                table
                    .timestamp("created_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.timestamp("last_used_at").nullable();
                table.primary(["id"]);
                table
                    .unique(["credential_id"])
                    .name("operator_passkey_credential_id_key");
                table
                    .foreign(["operator_id"])
                    .references("platform.operator", ["id"])
                    .name("operator_passkey_operator_id_fkey");
                table.check(
                    "operator_passkey_name_check",
                    db::raw!("length(name) >= 1 and length(name) <= 60"),
                );
                table
                    .index(["operator_id"])
                    .name("operator_passkey_operator");
            })
            .await?;
    }
    if !tx
        .schema()
        .has_table("platform.operator_passkey_challenge")
        .await?
    {
        tx.schema()
            .create("platform.operator_passkey_challenge", |table| {
                table.uuid("id").default(db::raw!("uuidv7()"));
                // nessuno all'accesso: l'operatore si sa solo dalla passkey firmata
                table.uuid("operator_id").nullable();
                table.jsonb("state");
                table.timestamp("expires_at").default(db::raw!(
                    "((now() at time zone 'utc') + '00:05:00'::interval)"
                ));
                table.primary(["id"]);
                table
                    .foreign(["operator_id"])
                    .references("platform.operator", ["id"])
                    .name("operator_passkey_challenge_operator_id_fkey");
                table
                    .index(["operator_id"])
                    .name("operator_passkey_challenge_operator");
            })
            .await?;
    }
    // SQL: grant ad `app_user`, che fa girare la console
    tx.query(
        "grant select, insert, update, delete on platform.operator_passkey to app_user;
         grant select, insert, delete on platform.operator_passkey_challenge to app_user;",
    )
    .unprepared()
    .await?;
    Ok(())
}

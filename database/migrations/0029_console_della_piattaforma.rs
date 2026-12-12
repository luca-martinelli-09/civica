//! La console della piattaforma (`docs/console-struttura.md`): enti archiviati (non si aprono più,
//! si ripristinano entro 30 giorni) con l'esportazione da scaricare prima di eliminarli; operatori
//! invitati (senza password finché non accettano il link di 48 ore), eliminati (la riga resta per
//! lo storico) e con l'ultimo accesso; sessioni con IP e browser; il registro delle azioni degli
//! operatori. Si può rilanciare: colonne e tabelle si aggiungono se mancano.
use laravel::db::{self, AnyTransaction, Raw};

fn adesso() -> Raw {
    db::raw!("(now() at time zone 'utc')")
}

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx
        .schema()
        .has_column("platform.tenant", "archived_at")
        .await?
    {
        tx.schema()
            .alter("platform.tenant", |table| {
                table.timestamp("archived_at").nullable();
                // l'archivio dell'ente cifrato con la chiave della piattaforma, sul disco di Laravel
                table.text("export_path").nullable();
                table.timestamp("exported_at").nullable();
                table.timestamp("export_downloaded_at").nullable();
                table.drop_check("tenant_status_check");
                table.check(
                    "tenant_status_check",
                    db::raw!("status in ('active', 'inactive', 'archived')"),
                );
                table.check(
                    "tenant_archived_check",
                    db::raw!("(status = 'archived') = (archived_at is not null)"),
                );
            })
            .await?;
    }
    if !tx
        .schema()
        .has_column("platform.operator", "deleted_at")
        .await?
    {
        tx.schema()
            .alter("platform.operator", |table| {
                // senza password finché l'invitato non sceglie la sua
                table.text("password_hash").nullable().change();
                table.timestamp("deleted_at").nullable();
                table.timestamp("last_login_at").nullable();
                table.check(
                    "operator_deleted_check",
                    db::raw!("deleted_at is null or not active"),
                );
            })
            .await?;
        tx.schema()
            .alter("platform.operator_session", |table| {
                table.text("ip").nullable();
                table.text("user_agent").nullable();
            })
            .await?;
    }
    if !tx.schema().has_table("platform.operator_invite").await? {
        tx.schema()
            .create("platform.operator_invite", |table| {
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.uuid("operator_id");
                table.binary("token_hash");
                table.timestamp("expires_at");
                table.timestamp("used_at").nullable();
                table.timestamp("created_at").default(adesso());
                table.primary(["id"]);
                table
                    .foreign(["operator_id"])
                    .references("platform.operator", ["id"])
                    .name("operator_invite_operator_id_fkey");
                table
                    .unique(["token_hash"])
                    .name("operator_invite_token_hash_key");
            })
            .await?;
    }
    if !tx.schema().has_table("platform.operator_action").await? {
        tx.schema()
            .create("platform.operator_action", |table| {
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.uuid("operator_id");
                // `tenant.create`, `operator.invite`, `profile.password`…
                table.text("action");
                // `tenant`, `operator`, `access_recovery`, `session`
                table.text("target_type").nullable();
                table.uuid("target_id").nullable();
                table.jsonb("details").default("{}");
                table.text("ip").nullable();
                table.timestamp("at").default(adesso());
                table.primary(["id"]);
                table
                    .foreign(["operator_id"])
                    .references("platform.operator", ["id"])
                    .name("operator_action_operator_id_fkey");
                table.check(
                    "operator_action_details_check",
                    db::raw!("jsonb_typeof(details) = 'object'"),
                );
            })
            .await?;
    }
    // SQL: indici con `desc`; grant per colonna e per tabella ad `app_user`, che fa girare la
    // console (gli operatori li scrive la console, non più solo `operator-add`)
    tx.query(
        "create index if not exists operator_action_at on platform.operator_action (at desc);
         create index if not exists operator_action_target
             on platform.operator_action (target_type, target_id, at desc);
         grant insert (email, name) on platform.operator to app_user;
         grant update (email, name, active, deleted_at, last_login_at) on platform.operator to app_user;
         grant update (name, archived_at, export_path, exported_at, export_downloaded_at)
             on platform.tenant to app_user;
         grant select, insert, update, delete on platform.operator_invite to app_user;
         grant select, insert on platform.operator_action to app_user;",
    )
    .unprepared()
    .await?;
    Ok(())
}

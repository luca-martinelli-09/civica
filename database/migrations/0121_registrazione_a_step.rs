//! Registrazione delle famiglie a step: il flusso scelto dall'ente (`null` = quello predefinito) e i
//! dati di chi si è registrato, cifrati, in attesa che apra il link dell'invito.
//! Si può rilanciare.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_table("family_signup_request").await? {
        tx.schema()
            .create("family_signup_request", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("family_signup_request_tenant_id_fkey");
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.uuid("person_id");
                table.binary("payload_enc");
                table
                    .timestamp("created_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.primary(["tenant_id", "id"]);
                table
                    .unique(["tenant_id", "person_id"])
                    .name("family_signup_request_person_id_key");
                table
                    .foreign(["tenant_id", "person_id"])
                    .references("person", ["tenant_id", "id"])
                    .name("family_signup_request_person_id_fkey")
                    .cascade_on_delete();
            })
            .await?;
    }
    // SQL: colonna della piattaforma con il suo permesso, RLS con la portata sulla persona, audit
    // (che redige le colonne `_enc`) e permessi
    tx.query(
        r#"alter table platform.tenant add column if not exists family_signup_flow jsonb;
         grant update (family_signup_flow) on platform.tenant to app_user;
         alter table family_signup_request enable row level security;
         alter table family_signup_request force row level security;
         drop policy if exists tenant_isolation on family_signup_request;
         create policy tenant_isolation on family_signup_request using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop policy if exists reach on family_signup_request;
         create policy reach on family_signup_request as restrictive using (app_visible(person_id)) with check (app_visible(person_id));
         drop trigger if exists audit on family_signup_request;
         create trigger audit after insert or delete or update on family_signup_request for each row execute function audit_row();
         grant select, insert, update, delete on family_signup_request to app_user;"#,
    )
    .unprepared()
    .await?;
    Ok(())
}

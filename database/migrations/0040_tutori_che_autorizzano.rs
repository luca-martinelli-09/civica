//! Più tutori possono autorizzare il rapporto di un minore con l'ente: una riga per tutore in
//! `person_relationship_guardian_consent` al posto della coppia `guardian_consent_person_id` e
//! `guardian_consent_at` di `person_relationship`, che si copia qui e poi si toglie.
//! Si può rilanciare: la tabella si crea se manca, la copia avviene solo se le colonne vecchie ci
//! sono ancora, policy e trigger si ricreano uguali.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx
        .schema()
        .has_table("person_relationship_guardian_consent")
        .await?
    {
        tx.schema()
            .create("person_relationship_guardian_consent", |table| {
                table.uuid("tenant_id").default(db::raw!("app_tenant()"));
                table
                    .foreign(["tenant_id"])
                    .references("platform.tenant", ["id"])
                    .name("person_relationship_guardian_consent_tenant_id_fkey");
                table.uuid("id").default(db::raw!("uuidv7()"));
                table.uuid("relationship_id");
                table.uuid("guardian_id");
                table
                    .timestamp("consented_at")
                    .default(db::raw!("(now() at time zone 'utc')"));
                table.primary(["tenant_id", "id"]);
                table
                    .unique(["tenant_id", "relationship_id", "guardian_id"])
                    .name("person_relationship_guardian_consent_key");
                table
                    .foreign(["tenant_id", "relationship_id"])
                    .references("person_relationship", ["tenant_id", "id"])
                    .name("person_relationship_guardian_consent_relationship_fkey")
                    .cascade_on_delete();
                table
                    .foreign(["tenant_id", "guardian_id"])
                    .references("person", ["tenant_id", "id"])
                    .name("person_relationship_guardian_consent_tenant_id_guardian_id_fkey");
            })
            .await?;
    }
    // SQL: la RLS forzata vale anche per il proprietario, quindi la copia va ente per ente
    // (`app.tenant_id` locale alla transazione); prima del trigger d'audit, è storia già registrata
    if tx
        .schema()
        .has_column("person_relationship", "guardian_consent_person_id")
        .await?
    {
        tx.query(
            r#"do $$
declare t uuid;
begin
    for t in select id from platform.tenant loop
        perform set_config('app.tenant_id', t::text, true);
        insert into person_relationship_guardian_consent (tenant_id, relationship_id, guardian_id, consented_at)
        select tenant_id, id, guardian_consent_person_id, coalesce(guardian_consent_at, (now() at time zone 'utc'))
        from person_relationship where guardian_consent_person_id is not null
        on conflict do nothing;
    end loop;
    perform set_config('app.tenant_id', '', true);
end $$;"#,
        )
        .statement()
        .await?;
        tx.schema()
            .alter("person_relationship", |table| {
                table.drop_foreign("person_relationship_tenant_id_guardian_consent_person_id_fkey");
                table.drop_column(["guardian_consent_person_id", "guardian_consent_at"]);
            })
            .await?;
    }
    // SQL: RLS dell'ente, la portata del rapporto (chi non vede il minore non vede chi l'ha
    // autorizzato), trigger d'audit e permessi di app_user, come per ogni tabella dell'ente
    tx.query(
        "alter table person_relationship_guardian_consent enable row level security;
         alter table person_relationship_guardian_consent force row level security;
         drop policy if exists tenant_isolation on person_relationship_guardian_consent;
         create policy tenant_isolation on person_relationship_guardian_consent
             using (tenant_id = app_tenant()) with check (tenant_id = app_tenant());
         drop policy if exists reach on person_relationship_guardian_consent;
         create policy reach on person_relationship_guardian_consent as restrictive
             using (exists (select 1 from person_relationship r where r.tenant_id = person_relationship_guardian_consent.tenant_id and r.id = relationship_id))
             with check (exists (select 1 from person_relationship r where r.tenant_id = person_relationship_guardian_consent.tenant_id and r.id = relationship_id));
         drop trigger if exists audit on person_relationship_guardian_consent;
         create trigger audit after insert or delete or update on person_relationship_guardian_consent
             for each row execute function audit_row();
         grant select, insert, update, delete on person_relationship_guardian_consent to app_user;",
    )
    .unprepared()
    .await?;
    Ok(())
}

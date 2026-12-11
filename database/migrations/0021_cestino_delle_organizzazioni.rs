//! Cestino e unione dei doppioni delle organizzazioni, come per le persone: un'organizzazione
//! eliminata sparisce da elenchi e ricerche ma resta con i suoi collegamenti, ripristinabile; una
//! unita in un'altra le passa ogni riferimento e resta, nel cestino, con il segno di dove è finita.
//! Si può rilanciare: le colonne si aggiungono se mancano, vincoli e funzioni si ricreano uguali.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_column("organization", "deleted_at").await? {
        tx.schema()
            .alter("organization", |table| {
                table.timestamp("deleted_at").nullable();
                table.uuid("deleted_by_account_id").nullable();
                table.uuid("merged_into_organization_id").nullable();
                table
                    .foreign(["tenant_id", "deleted_by_account_id"])
                    .references("account", ["tenant_id", "id"])
                    .name("organization_tenant_id_deleted_by_account_id_fkey");
            })
            .await?;
    }
    // SQL: chiave esterna con `on delete set null (colonna)`, che lo schema builder non fa: togliere
    // l'organizzazione tenuta svuota solo il segno, non `tenant_id`
    tx.query(
        "alter table organization drop constraint if exists organization_tenant_id_merged_into_organization_id_fkey;
         alter table organization add constraint organization_tenant_id_merged_into_organization_id_fkey
             foreign key (tenant_id, merged_into_organization_id) references organization (tenant_id, id)
             on delete set null (merged_into_organization_id);",
    )
    .unprepared()
    .await?;

    // SQL: il soggetto comune prende anche il cestino dell'organizzazione, come per la persona,
    // così `/parties` e chi legge `party` la lasciano fuori da sé
    tx.query(
        r#"create or replace function sync_party_from_organization() returns trigger
    language plpgsql
    as $$
begin
    if tg_op = 'DELETE' then
        delete from party where tenant_id = old.tenant_id and id = old.id;
        return old;
    elsif tg_op = 'INSERT' then
        insert into party (tenant_id, id, kind, display_name, tax_code, email, phone, created_at,
                           deleted_at)
        values (new.tenant_id, new.id, 'organization', new.name, new.tax_code, new.email,
                new.phone, new.created_at, new.deleted_at);
    else
        update party set display_name = new.name, tax_code = new.tax_code, email = new.email,
                         phone = new.phone, deleted_at = new.deleted_at
        where tenant_id = new.tenant_id and id = new.id;
    end if;
    return new;
end $$;"#,
    )
    .statement()
    .await?;

    // SQL: funzione del database che sposta i riferimenti del doppione su chi resta, come
    // `merge_person_refs`: ogni chiave esterna verso l'organizzazione e i collegamenti diretti al
    // soggetto (non le colonne generate, che seguono da sé, né i documenti fiscali, immutabili).
    tx.query(
        r#"create or replace function merge_organization_refs(kept uuid, merged uuid) returns void
    language plpgsql security definer set search_path = public, pg_temp
    as $$
declare
    fk record;
    r record;
begin
    -- una relazione fra le due diventerebbe una relazione con sé stessa
    delete from organization_relation
     where (organization_id = kept and related_organization_id = merged)
        or (organization_id = merged and related_organization_id = kept);
    update membership m set ended_on = greatest((now() at time zone 'Europe/Rome')::date, m.admitted_on), end_reason = 'merge'
     where m.organization_id = merged and m.ended_on is null
       and exists (select 1 from membership k where k.organization_id = kept and k.ended_on is null
                     and k.legal_entity_id = m.legal_entity_id);
    -- Riga per riga: dove chi resta ha già la stessa riga (lo stesso contatto, la stessa cosa da
    -- fare) quella del doppione si toglie.
    for fk in
        select c.conrelid::regclass::text as tab, a.attname as col
        from pg_constraint c
        join pg_attribute a on a.attrelid = c.conrelid and a.attnum = c.conkey[2]
        where c.contype = 'f' and array_length(c.conkey, 1) = 2 and a.attgenerated = ''
          and (c.confrelid = 'organization'::regclass
               or (c.confrelid = 'party'::regclass
                   and c.conrelid::regclass::text not in ('fiscal_document', 'person', 'organization')))
          and c.conrelid::regclass::text <> 'organization'
    loop
        for r in execute format('select ctid from %I where %I = $1', fk.tab, fk.col) using merged loop
            begin
                execute format('update %I set %I = $1 where ctid = $2', fk.tab, fk.col) using kept, r.ctid;
            exception when unique_violation then
                execute format('delete from %I where ctid = $1', fk.tab) using r.ctid;
            end;
        end loop;
    end loop;
end $$"#,
    )
    .statement()
    .await?;
    tx.query("grant execute on function merge_organization_refs to app_user")
        .statement()
        .await?;
    Ok(())
}

//! Le note degli operatori valgono per il soggetto (anagrafica unica): una nota è di una persona o
//! di un'organizzazione, con `party_id` ricavato dalla coppia come nelle altre tabelle a coppia. La
//! tabella resta `person_note`, con la sua RLS e il suo audit. Si può rilanciare: ogni passo controlla
//! se c'è già.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: colonna generata, chiavi composte, vincolo di controllo e indice con `desc`, che lo schema
    // builder non fa; `if not exists` e `drop … if exists` per poterla rilanciare
    tx.query(
        "alter table person_note alter column person_id drop not null;
         alter table person_note add column if not exists organization_id uuid;
         alter table person_note drop constraint if exists person_note_tenant_id_organization_id_fkey;
         alter table person_note add constraint person_note_tenant_id_organization_id_fkey
             foreign key (tenant_id, organization_id) references organization (tenant_id, id) on delete cascade;
         alter table person_note drop constraint if exists person_note_party_check;
         alter table person_note add constraint person_note_party_check
             check (num_nonnulls(person_id, organization_id) = 1);
         alter table person_note add column if not exists party_id uuid
             generated always as (coalesce(person_id, organization_id)) stored;
         alter table person_note drop constraint if exists person_note_tenant_id_party_id_fkey;
         alter table person_note add constraint person_note_tenant_id_party_id_fkey
             foreign key (tenant_id, party_id) references party (tenant_id, id);
         create index if not exists person_note_party on person_note (tenant_id, party_id, created_at desc);",
    )
    .unprepared()
    .await?;
    Ok(())
}

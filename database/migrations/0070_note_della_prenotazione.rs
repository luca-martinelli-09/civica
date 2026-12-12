//! Le note degli operatori su una prenotazione: sono note della persona che ha prenotato
//! (`person_note`, con la sua visibilità, RLS e audit) che ricordano anche la prenotazione, così
//! compaiono nella pagina della prenotazione e nella scheda della persona. Tolta la prenotazione,
//! le sue note vanno con lei. Si può rilanciare: ogni passo controlla se c'è già.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: chiave composta con `on delete cascade` e indice con `desc`, che lo schema builder non
    // fa; `if not exists` e `drop … if exists` per poterla rilanciare
    tx.query(
        "alter table person_note add column if not exists booking_id uuid;
         alter table person_note drop constraint if exists person_note_tenant_id_booking_id_fkey;
         alter table person_note add constraint person_note_tenant_id_booking_id_fkey
             foreign key (tenant_id, booking_id) references booking (tenant_id, id) on delete cascade;
         create index if not exists person_note_booking on person_note (tenant_id, booking_id, created_at desc)
             where booking_id is not null;",
    )
    .unprepared()
    .await?;
    Ok(())
}

//! La quota associativa pagata dentro l'iscrizione a un corso: il periodo coperto senza un suo
//! addebito porta l'iscrizione che lo comprende. Se l'iscrizione si cancella il periodo resta, senza
//! il collegamento. Si può rilanciare: ogni passo controlla se c'è già.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: la chiave composta con `on delete set null (enrollment_id)`, che lo schema builder non fa
    // (lascerebbe a null anche `tenant_id`); `if not exists` e `drop … if exists` per poterla rilanciare
    tx.query(
        "alter table membership_period add column if not exists enrollment_id uuid;
         alter table membership_period drop constraint if exists membership_period_tenant_id_enrollment_id_fkey;
         alter table membership_period add constraint membership_period_tenant_id_enrollment_id_fkey
             foreign key (tenant_id, enrollment_id) references enrollment (tenant_id, id)
             on delete set null (enrollment_id);
         create index if not exists membership_period_enrollment on membership_period (tenant_id, enrollment_id);",
    )
    .unprepared()
    .await?;
    Ok(())
}

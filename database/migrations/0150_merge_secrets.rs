//! La fusione di due schede non cancella più righe con dati cifrati, che annullandola tornerebbero
//! illeggibili. Si può rilanciare.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: funzione di 0003, con l'IBAN del doppione chiuso e i suoi canali di notifica tolti
    tx.query(
        r#"create or replace function merge_person_refs(kept uuid, merged uuid) returns void
    language plpgsql security definer set search_path = public, pg_temp
    as $$
declare
    fk record;
    r record;
    op text;
begin
    if exists (select 1 from account where person_id = kept)
       and exists (select 1 from account where person_id = merged) then
        raise exception using errcode = 'P0001', message = 'merge.both_accounts';
    end if;
    update guardianship g set valid_to = greatest((now() at time zone 'Europe/Rome')::date, g.valid_from), end_reason = 'other'
     where g.valid_to is null
       and ((g.guardian_id = merged and (g.ward_id = kept or exists (
                 select 1 from guardianship k where k.valid_to is null and k.guardian_id = kept and k.ward_id = g.ward_id)))
         or (g.ward_id = merged and (g.guardian_id = kept or exists (
                 select 1 from guardianship k where k.valid_to is null and k.ward_id = kept and k.guardian_id = g.guardian_id))));
    update standing_group_membership g set valid_to = greatest((now() at time zone 'Europe/Rome')::date, g.valid_from)
     where g.person_id = merged and g.valid_to is null
       and exists (select 1 from standing_group_membership k where k.person_id = kept and k.valid_to is null
                     and k.standing_group_id = g.standing_group_id);
    update enrollment e set status = 'withdrawn', withdrawn_at = (now() at time zone 'utc'), withdrawal_reason = 'merge', ended_on = (now() at time zone 'Europe/Rome')::date
     where e.person_id = merged and e.status not in ('withdrawn', 'transferred', 'rejected')
       and exists (select 1 from enrollment k where k.person_id = kept and k.offer_id = e.offer_id
                     and k.status not in ('withdrawn', 'transferred', 'rejected'));
    update membership m set ended_on = greatest((now() at time zone 'Europe/Rome')::date, m.admitted_on), end_reason = 'merge'
     where m.person_id = merged and m.ended_on is null
       and exists (select 1 from membership k where k.person_id = kept and k.ended_on is null
                     and k.legal_entity_id = m.legal_entity_id);
    -- un conto credito per entità: i movimenti del doppione passano al conto di chi resta
    update prepaid_entry e set prepaid_account_id = k.id
      from prepaid_account m join prepaid_account k on k.tenant_id = m.tenant_id and k.person_id = kept
                                                   and k.legal_entity_id = m.legal_entity_id
     where m.person_id = merged and e.tenant_id = m.tenant_id and e.prepaid_account_id = m.id;
    delete from prepaid_account m
     where m.person_id = merged
       and exists (select 1 from prepaid_account k where k.person_id = kept and k.legal_entity_id = m.legal_entity_id);
    -- un solo IBAN in corso per persona: quello del doppione si chiude, invece di sparire
    update payee_bank_account b set valid_to = greatest((now() at time zone 'Europe/Rome')::date, b.valid_from)
     where b.person_id = merged and b.valid_to is null
       and exists (select 1 from payee_bank_account k where k.person_id = kept and k.valid_to is null);
    -- i canali di notifica portano segreti che l'audit nasconde: annullando la fusione non si
    -- rifarebbero. Si tolgono fuori dall'operazione, e la persona li ricollega.
    op := current_setting('app.operation_id', true);
    perform set_config('app.operation_id', '', true);
    delete from notification_channel where person_id = merged;
    perform set_config('app.operation_id', coalesce(op, ''), true);
    -- Riga per riga: dove chi resta ha già la stessa riga (presenza alla stessa lezione, preferenza
    -- della stessa categoria, convocazione alla stessa adunanza…) quella del doppione si toglie.
    for fk in
        select c.conrelid::regclass::text as tab, a.attname as col
        from pg_constraint c
        join pg_attribute a on a.attrelid = c.conrelid and a.attnum = c.conkey[2]
        where c.contype = 'f' and c.confrelid = 'person'::regclass and array_length(c.conkey, 1) = 2
          and c.conrelid::regclass::text not in ('message', 'person', 'person_merge', 'person_not_duplicate')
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
    Ok(())
}

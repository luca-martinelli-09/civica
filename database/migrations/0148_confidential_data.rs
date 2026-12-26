//! Dati riservati: il segreto dei webhook non resta nell'audit, e l'anonimizzazione svuota anche le
//! righe d'audit delle modifiche, degli infortuni e delle revisioni dei dati. Si può rilanciare.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: funzione dell'audit di 0011, che ora nasconde anche una colonna `secret`
    tx.query(
        r#"create or replace function audit_redact(j jsonb) returns jsonb
    language sql immutable
    as $$
    select jsonb_object_agg(key, case when key ~ '(^secret|_hash|_enc)$' and value <> 'null' then '"[redatto]"' else value end)
    from jsonb_each(j)
$$;"#,
    )
    .statement()
    .await?;
    // SQL: le righe già scritte, un ente alla volta, con la RLS che vale anche qui
    tx.query(
        r#"do $$ declare t uuid; begin
         for t in select id from platform.tenant loop
             perform set_config('app.tenant_id', t::text, true);
             update audit_log set before = audit_redact(before), after = audit_redact(after)
                 where entity = 'webhook_subscription';
         end loop;
         perform set_config('app.tenant_id', '', true);
         end $$;"#,
    )
    .unprepared()
    .await?;
    // SQL: funzione di 0117. Una modifica registra solo le colonne cambiate, senza la persona: si
    // trova dalla riga d'audit che ha creato o tolto lo stesso record.
    tx.query(
        r#"create or replace function audit_forget_person(p uuid, rewritten uuid[] default '{}') returns bigint
    language sql security definer set search_path = public, pg_temp
    as $$
    with of_person as (
        select distinct entity, entity_id from audit_log
        where entity in ('person_document', 'person_note', 'message', 'unsubscribe_token',
                         'notification_preference', 'notification_channel', 'person_not_duplicate',
                         'payee_bank_account', 'contact_point', 'contact_log_party', 'task_assignee',
                         'task_contact', 'injury', 'data_review_request', 'booking',
                         'booking_participant')
          and p::text in (before ->> 'person_id', after ->> 'person_id',
                          before ->> 'other_person_id', after ->> 'other_person_id')),
    forgotten as (
        update audit_log l set before = null, after = null
        where (entity = 'person' and entity_id = p)
           or (entity = 'account' and entity_id in (select id from account where person_id = p))
           or (entity = 'contact_log' and p::text in (before ->> 'by_person_id', after ->> 'by_person_id'))
           -- cose da fare riscritte (il nome nel testo), contatti e infortuni cancellati con lei: le righe d'audit portano il testo
           or (entity in ('task', 'contact_log', 'injury', 'bulk_change') and entity_id = any(rewritten))
           or (entity = 'task' and p::text in (before ->> 'closed_by_person_id', after ->> 'closed_by_person_id'))
           or exists (select 1 from of_person o where o.entity = l.entity
                      and (o.entity_id = l.entity_id
                           or (l.entity_id is null
                               and p::text in (l.before ->> 'person_id', l.after ->> 'person_id',
                                               l.before ->> 'other_person_id', l.after ->> 'other_person_id'))))
        returning 1
    )
    select count(*) from forgotten
    $$;"#,
    )
    .statement()
    .await?;
    Ok(())
}

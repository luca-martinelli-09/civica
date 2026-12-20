//! Vincolo dei file ai permessi originali e verifica di possesso della chat.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_column("export_run","authorization_hash").await? {
        tx.schema().alter("export_run",|table| {
            table.binary("authorization_hash").nullable();
        }).await?;
    }
    if !tx.schema().has_column("notification_channel","bot_hash").await? {
        tx.schema().alter("notification_channel",|table| {
            table.binary("bot_hash").nullable();
            table.binary("challenge_hash").nullable();
            table.timestamp("challenge_until").nullable();
        }).await?;
    }
    // SQL: la riga di audit registra solo il cambio di preferenza. L'indirizzo
    // e i dati di verifica non devono comparire nemmeno nelle differenze parziali.
    tx.query(r#"create or replace function audit_notification_channel() returns trigger
       language plpgsql as $$
       declare
          r notification_channel%rowtype;
       begin
         r := case when tg_op='DELETE' then old else new end;
         if tg_op='UPDATE' and old.enabled = new.enabled and old.address is not distinct from new.address then
            return null;
         end if;
         insert into audit_log (tenant_id, account_id, operator_id, operation_id, ip, action, entity, entity_id, before, after)
         values (r.tenant_id, app_setting_uuid('app.account_id'), app_setting_uuid('app.operator_id'),
            app_setting_uuid('app.operation_id'), nullif(current_setting('app.ip',true),''),
            case tg_op when 'INSERT' then 'create' when 'UPDATE' then 'update' else 'delete' end,
            'notification_channel', null,
            case when tg_op <> 'INSERT' then jsonb_build_object('channel',old.channel,'enabled',old.enabled) end,
            case when tg_op <> 'DELETE' then jsonb_build_object('channel',new.channel,'enabled',new.enabled) end);
         return null;
       end $$;
       drop trigger if exists audit on notification_channel;
       create trigger audit after insert or update or delete on notification_channel
           for each row execute function audit_notification_channel();
       do $$
       declare t uuid;
       begin
         for t in select id from platform.tenant loop
           perform set_config('app.tenant_id', t::text, true);
           update audit_log set before = before - 'address' - 'person_id', after = after - 'address' - 'person_id'
             where entity = 'notification_channel' and (before ?| array['address','person_id'] or after ?| array['address','person_id']);
           update notification_channel set enabled = false, address = null
             where channel = 'telegram' and bot_hash is null and (enabled or address is not null);
         end loop;
         perform set_config('app.tenant_id', '', true);
       end $$;"#).unprepared().await?;
    Ok(())
}

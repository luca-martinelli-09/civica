//! Registro delle email inviate (Impostazioni → Email inviate): ogni messaggio conta i tentativi,
//! si può annullare finché è in coda, e restano anche quelli non partiti (`skipped`, col motivo).
//! Un rinvio punta al messaggio da cui nasce e a chi l'ha chiesto; l'origine (prenotazione,
//! iscrizione, documento) porta alla sua pagina. I rimbalzi del provider segnano il messaggio.
//! Si può rilanciare: le colonne si aggiungono se mancano, vincoli e indici si ricreano.
use laravel::db::{self, AnyTransaction};

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    if !tx.schema().has_column("message", "attempts").await? {
        tx.schema()
            .alter("message", |table| {
                table.integer("attempts").default(0);
                table.timestamp("last_attempt_at").nullable();
                table.timestamp("cancelled_at").nullable();
                // `suppressed`, `deceased`, `opt_out`: perché un messaggio non è partito
                table.text("skip_reason").nullable();
                // da dove nasce: `booking`, `enrollment`, `fiscal_document`, `estimate`
                table.text("source_type").nullable();
                table.uuid("source_id").nullable();
                table.uuid("resent_from_id").nullable();
                // chi ha chiesto a mano un nuovo tentativo o un rinvio
                table.uuid("sent_by_account_id").nullable();
                table
                    .foreign(["tenant_id", "sent_by_account_id"])
                    .references("account", ["tenant_id", "id"])
                    .name("message_tenant_id_sent_by_account_id_fkey");
                table.check(
                    "message_skip_reason_check",
                    db::raw!(
                        "skip_reason in ('suppressed', 'deceased', 'opt_out') and status = 'skipped'
                         or skip_reason is null and status <> 'skipped'"
                    ),
                );
            })
            .await?;
    }
    // SQL: il nuovo elenco degli stati; la chiave del rinvio con `on delete set null
    // (resent_from_id)` (l'anonimizzazione cancella i messaggi della persona); gli indici con `desc`
    tx.query(
        "alter table message drop constraint if exists message_status_check;
         alter table message add constraint message_status_check
             check (status in ('queued', 'sent', 'failed', 'bounced', 'cancelled', 'skipped'));
         alter table message drop constraint if exists message_tenant_id_resent_from_id_fkey;
         alter table message add constraint message_tenant_id_resent_from_id_fkey
             foreign key (tenant_id, resent_from_id) references message (tenant_id, id)
             on delete set null (resent_from_id);
         create index if not exists message_queued_at on message (tenant_id, queued_at desc);
         create index if not exists message_recipient on message (tenant_id, lower(recipient), sent_at desc);",
    )
    .unprepared()
    .await?;
    // SQL: il webhook dei rimbalzi non ha un ente e la RLS forzata vale anche per il proprietario:
    // la funzione guarda ente per ente (`app.tenant_id` locale) e segna il messaggio più recente
    tx.query(
        r#"create or replace function message_bounce(addr text, ref text, why text) returns boolean
    language plpgsql security definer set search_path = public, pg_temp
    as $$
declare
    t uuid;
    m record;
    best_tenant uuid;
    best_id uuid;
    best_at timestamp;
    prev text := coalesce(current_setting('app.tenant_id', true), '');
begin
    for t in select id from platform.tenant loop
        perform set_config('app.tenant_id', t::text, true);
        select id, sent_at into m from message
         where status = 'sent' and channel = 'email' and sent_at is not null
           and (case when ref is not null then provider_ref = ref
                     else lower(recipient) = lower(trim(addr))
                          and sent_at > (now() at time zone 'utc') - interval '3 days' end)
         order by sent_at desc limit 1;
        if found and (best_at is null or m.sent_at > best_at) then
            best_tenant := t; best_id := m.id; best_at := m.sent_at;
        end if;
    end loop;
    if best_id is not null then
        perform set_config('app.tenant_id', best_tenant::text, true);
        update message set status = 'bounced', error = why where id = best_id;
    end if;
    perform set_config('app.tenant_id', prev, true);
    return best_id is not null;
end $$;"#,
    )
    .statement()
    .await?;
    // SQL: la esegue solo app_user (Postgres la dà a `public` quando la crea)
    tx.query(
        "revoke execute on function message_bounce from public;
         grant execute on function message_bounce to app_user;",
    )
    .unprepared()
    .await?;
    Ok(())
}

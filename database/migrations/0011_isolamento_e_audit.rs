//! Isolamento fra enti (RLS), ruoli limitati, audit automatico e permessi di `app_user`.
//!
//! Resta SQL (funzioni, blocchi `do`, policy, trigger, grant), un'istruzione per chiamata.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // Nasconde nell'audit i valori degli hash e dei campi cifrati.
    tx.query(
        r#"create function audit_redact(j jsonb) returns jsonb
    language sql immutable
    as $$
    select jsonb_object_agg(key, case when key ~ '(_hash|_enc)$' and value <> 'null' then '"[redatto]"' else value end)
    from jsonb_each(j)
$$;"#,
    )
    .statement()
    .await?;

    // Il trigger d'audit: registra in `audit_log` autore, IP e prima/dopo delle colonne cambiate.
    tx.query(
        r#"create function audit_row() returns trigger
    language plpgsql
    as $$
declare
    full_row jsonb := case when tg_op = 'DELETE' then to_jsonb(old) else to_jsonb(new) end;
    old_row jsonb := case when tg_op <> 'INSERT' then to_jsonb(old) - '{last_login_at,last_seen_at}'::text[] end;
    new_row jsonb := case when tg_op <> 'DELETE' then to_jsonb(new) - '{last_login_at,last_seen_at}'::text[] end;
begin
    if tg_op = 'UPDATE' then
        -- prima e dopo delle sole colonne cambiate: bastano per sapere che cosa è successo e per annullarlo
        select jsonb_object_agg(o.key, o.value), jsonb_object_agg(o.key, new_row -> o.key)
          into old_row, new_row
          from jsonb_each(old_row) o
         where o.value is distinct from new_row -> o.key;
        if old_row is null then
            return null;
        end if;
    end if;
    insert into audit_log (tenant_id, account_id, operator_id, operation_id, ip, action, entity, entity_id, before, after)
    values ((full_row ->> 'tenant_id')::uuid,
            app_setting_uuid('app.account_id'),
            app_setting_uuid('app.operator_id'),
            app_setting_uuid('app.operation_id'),
            nullif(current_setting('app.ip', true), ''),
            case tg_op when 'INSERT' then 'create' when 'UPDATE' then 'update' else 'delete' end,
            tg_table_name,
            (full_row ->> 'id')::uuid,
            audit_redact(old_row),
            audit_redact(new_row));
    return null;
end $$;"#,
    )
    .statement()
    .await?;

    // Annulla un'operazione rifacendo al contrario le righe d'audit.
    tx.query(
        r#"create function undo_operation(op uuid) returns integer
    language plpgsql security definer set search_path = public, pg_temp
    as $$
declare
    r record;
    cols text;
    n integer := 0;
begin
    for r in select * from audit_log where operation_id = op and action in ('create', 'update', 'delete')
             order by at desc, id desc
    loop
        if r.action = 'update' then
            -- le colonne generate (es. party_id) si ricalcolano da sole
            select string_agg(format('%I', k), ', ') into cols from jsonb_object_keys(r.before) k
            where not exists (select 1 from information_schema.columns c
                              where c.table_schema = 'public' and c.table_name = r.entity
                                and c.column_name = k and c.is_generated = 'ALWAYS');
            if cols is null then
                continue;
            end if;
            execute format('update %I set (%s) = (select %s from jsonb_populate_record(null::%I, $1)) where id = $2',
                           r.entity, cols, cols, r.entity)
                using r.before, r.entity_id;
        elsif r.action = 'create' then
            execute format('delete from %I where id = $1', r.entity) using r.entity_id;
        else
            select string_agg(format('%I', c.column_name), ', ' order by c.ordinal_position) into cols
            from information_schema.columns c
            where c.table_schema = 'public' and c.table_name = r.entity and c.is_generated = 'NEVER';
            execute format('insert into %I (%s) select %s from jsonb_populate_record(null::%I, $1)',
                           r.entity, cols, cols, r.entity)
                using r.before;
        end if;
        n := n + 1;
    end loop;
    return n;
end $$;"#,
    )
    .statement()
    .await?;

    // Le persone alla portata dell'account corrente (`null` = tutte), secondo i suoi ruoli.
    tx.query(
        r#"create function app_reach() returns text
    language sql stable
    as $$
    with me as (
        select a.id, a.person_id from account a
        where a.id = nullif(current_setting('app.account_id', true), '')::uuid),
    live as (
        select r.reach, ra.section_id, ra.standing_group_id
        from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
        where ra.account_id = (select id from me)
          and (now() at time zone 'Europe/Rome')::date >= ra.valid_from and (ra.valid_to is null or (now() at time zone 'Europe/Rome')::date <= ra.valid_to)),
    sections as (select section_id from live where reach = 'section'),
    own_offers as (
        select offer_id from offer_staff where person_id = (select person_id from me)
        union select offer_id from offer_teacher where person_id = (select person_id from me)
        union select offer_id from offer_schedule where staff_person_id = (select person_id from me)
        -- una lezione collettiva sua, anche da supplente: chi c'è, per registrarla
        union select offer_id from occurrence where staff_person_id = (select person_id from me)
            and assignment_id is null and enrollment_id is null),
    own_groups as (
        select standing_group_id from standing_group_membership
        where person_id = (select person_id from me) and (valid_to is null or valid_to >= (now() at time zone 'Europe/Rome')::date)),
    reached as (
        select e.person_id from enrollment e join offer o on o.tenant_id = e.tenant_id and o.id = e.offer_id
        where o.section_id in (select section_id from sections)
        union select s.person_id from offer_staff s join offer o on o.tenant_id = s.tenant_id and o.id = s.offer_id
        where o.section_id in (select section_id from sections)
        union select t.person_id from offer_teacher t join offer o on o.tenant_id = t.tenant_id and o.id = t.offer_id
        where o.section_id in (select section_id from sections)
        union select m.person_id from standing_group_membership m
        join standing_group g on g.tenant_id = m.tenant_id and g.id = m.standing_group_id
        where g.section_id in (select section_id from sections)
        union select person_id from person_relationship where section_id in (select section_id from sections)
        union select person_id from engagement where section_id in (select section_id from sections)
        union select person_id from standing_group_membership
        where standing_group_id in (select standing_group_id from live where reach = 'group')
        union select e.person_id from enrollment e
        where exists (select 1 from live where reach = 'own') and e.offer_id in (select offer_id from own_offers)
        union select e.person_id from assignment a join enrollment e on e.tenant_id = a.tenant_id and e.id = a.enrollment_id
        where exists (select 1 from live where reach = 'own') and a.staff_person_id = (select person_id from me)
        union select e.person_id from occurrence l join enrollment e on e.tenant_id = l.tenant_id and e.id = l.enrollment_id
        where exists (select 1 from live where reach = 'own') and l.staff_person_id = (select person_id from me)
        union select person_id from standing_group_membership
        where exists (select 1 from live where reach = 'own') and standing_group_id in (select standing_group_id from own_groups)),
    base as (
        select person_id from reached
        union select person_id from me
        -- chi ha inserito lui: altrimenti una persona appena creata sparirebbe prima dell'iscrizione
        union select entity_id from audit_log
        where entity = 'person' and action = 'create' and account_id = (select id from me))
    select case
        when not exists (select 1 from live) or exists (select 1 from live where reach = 'all') then null
        else (select coalesce(array_agg(distinct x), '{}')::text from (
            select person_id as x from base
            union select g.guardian_id from guardianship g where g.ward_id in (select person_id from base)
            union select g.ward_id from guardianship g where g.guardian_id = (select person_id from me)) v
            where x is not null)
    end
$$;"#,
    )
    .statement()
    .await?;

    // Una persona è visibile se rientra in `app.reach` (o se la portata è vuota).
    tx.query(
        r#"create function app_visible(p uuid) returns boolean
    language sql stable
    as $$
    -- case e non or: l'ordine di un or non è garantito e '' non è un array
    select case when coalesce(current_setting('app.reach', true), '') = '' then true
                else p is null or p = any(current_setting('app.reach', true)::uuid[]) end
$$;"#,
    )
    .statement()
    .await?;

    // Una persona appena creata entra subito nella portata dell'account che l'ha inserita.
    tx.query(
        r#"create function reach_new_person() returns trigger
    language plpgsql
    as $$
begin
    if coalesce(current_setting('app.reach', true), '') <> '' then
        perform set_config('app.reach', (current_setting('app.reach')::uuid[] || new.id)::text, true);
    end if;
    return new;
end
$$;"#,
    )
    .statement()
    .await?;

    // Diritto alla cancellazione (gdpr.rs): l'audit registra la scheda intera alla creazione e
    // prima/dopo di ogni modifica, e app_user non può modificarlo. Questa funzione del proprietario,
    // dentro la RLS dell'ente, svuota prima e dopo delle righe della persona anonimizzata, dei suoi
    // account e delle righe cancellate con lei (`ERASE`); restano chi ha fatto cosa e quando.
    tx.query(
        r#"create function audit_forget_person(p uuid, rewritten uuid[] default '{}') returns bigint
    language sql security definer set search_path = public, pg_temp
    as $$
    with forgotten as (
        update audit_log set before = null, after = null
        where (entity = 'person' and entity_id = p)
           or (entity = 'account' and entity_id in (select id from account where person_id = p))
           or (entity = 'contact_log' and p::text in (before ->> 'by_person_id', after ->> 'by_person_id'))
           -- cose da fare riscritte (il nome nel testo) e contatti cancellati con lei: le righe d'audit portano il testo
           or (entity in ('task', 'contact_log') and entity_id = any(rewritten))
           or (entity = 'task' and p::text in (before ->> 'closed_by_person_id', after ->> 'closed_by_person_id'))
           or (entity in ('person_document', 'person_note', 'message', 'unsubscribe_token',
                          'notification_preference', 'person_not_duplicate', 'payee_bank_account',
                          'contact_point', 'contact_log_party', 'task_assignee', 'task_contact')
               and p::text in (before ->> 'person_id', after ->> 'person_id',
                               before ->> 'other_person_id', after ->> 'other_person_id'))
        returning 1
    )
    select count(*) from forgotten
    $$;"#,
    )
    .statement()
    .await?;

    // Ogni tabella di un ente vede solo le righe dell'ente impostato nella transazione (app.tenant_id),
    // anche per il proprietario. Una nuova tabella con tenant_id ripete queste tre istruzioni.
    tx.query(
        r#"do $$
declare t text;
begin
    for t in select c.relname from pg_class c join pg_attribute a on a.attrelid = c.oid and a.attname = 'tenant_id'
             where c.relnamespace = 'public'::regnamespace and c.relkind = 'r'
    loop
        execute format('alter table %I enable row level security', t);
        execute format('alter table %I force row level security', t);
        execute format('create policy tenant_isolation on %I using (tenant_id = app_tenant()) with check (tenant_id = app_tenant())', t);
    end loop;
end $$;"#,
    )
    .statement()
    .await?;

    // Ruoli limitati: oltre all'ente, una persona fuori dalla portata dell'account (app.reach) non si
    // vede né si tocca. Per ogni tabella, la colonna con la persona. Restano fuori le prenotazioni (chi
    // gestisce uno spazio vede anche chi prenota da fuori) e organi, staff e turni, che non sono dati
    // della persona.
    tx.query(
        r#"do $$
declare r record;
begin
    for r in select * from (values
        ('absence_notice', 'person_id'),
        ('account', 'person_id'),
        ('asset_loan', 'person_id'),
        ('attendance', 'person_id'),
        ('card', 'person_id'),
        ('charge', 'person_id'),
        ('compensation_declaration', 'person_id'),
        ('conduct_acceptance', 'person_id'),
        ('consent', 'person_id'),
        ('contact_log_party', 'person_id'),
        ('contact_point', 'person_id'),
        ('document_request', 'person_id'),
        ('engagement', 'person_id'),
        ('enrollment', 'person_id'),
        ('expense_claim', 'person_id'),
        ('guardian_signature', 'person_id'),
        ('issued_document', 'person_id'),
        ('loan_request', 'person_id'),
        ('membership', 'person_id'),
        ('membership_application', 'person_id'),
        ('message', 'person_id'),
        ('pass', 'person_id'),
        ('payment', 'payer_person_id'),
        ('payee_bank_account', 'person_id'),
        ('person', 'id'),
        ('person_document', 'person_id'),
        ('person_note', 'person_id'),
        ('person_relation', 'person_id'),
        ('person_relationship', 'person_id'),
        ('prepaid_account', 'person_id'),
        ('standing_group_membership', 'person_id')
    ) v(tbl, col)
    loop
        execute format('create policy reach on %I as restrictive using (app_visible(%I)) with check (app_visible(%I))',
                       r.tbl, r.col, r.col);
    end loop;
end $$;"#,
    )
    .statement()
    .await?;

    // La portata sul soggetto comune: le organizzazioni le vedono tutti gli operatori dell'ente,
    // le persone solo chi le raggiunge (come la policy `reach` di person).
    tx.query(
        r#"create policy reach on party as restrictive
    using (kind = 'organization' or app_visible(id))
    with check (kind = 'organization' or app_visible(id));"#,
    )
    .statement()
    .await?;

    // Un contatto si vede e si tocca solo se tutte le persone coinvolte sono alla portata. Le parti
    // fuori portata le nasconde la loro policy reach, anche al proprietario (RLS forzata): si leggono
    // con app.reach vuoto e lo si rimette subito (un errore annulla comunque la transazione).
    tx.query(
        r#"create function contact_log_reachable(log uuid) returns boolean
    language plpgsql
    as $$
declare
    reach text := current_setting('app.reach', true);
    people uuid[];
begin
    if coalesce(reach, '') = '' then
        return true;
    end if;
    perform set_config('app.reach', '', true);
    select array_agg(person_id) into people from contact_log_party
    where contact_log_id = log and person_id is not null;
    perform set_config('app.reach', reach, true);
    return people is null or people <@ reach::uuid[];
end $$;"#,
    )
    .statement()
    .await?;

    // La policy `reach` sui contatti.
    tx.query(
        r#"create policy reach on contact_log as restrictive
    using (contact_log_reachable(id)) with check (contact_log_reachable(id));"#,
    )
    .statement()
    .await?;

    // Il trigger che aggiunge la persona nuova alla portata.
    tx.query(
        r#"create trigger reach_new_person
    before insert
    on person
    for each row
    execute function reach_new_person();"#,
    )
    .statement()
    .await?;

    // Audit automatico: ogni scrittura su una tabella di un ente finisce in audit_log con autore, IP e
    // prima/dopo delle colonne cambiate. Fuori: i registri che sono già storia (log, eventi,
    // sessioni, token), `party` finché è una copia di persone e organizzazioni (le loro scritture
    // sono già registrate) e quelli che lo hanno ridotto qui sotto.
    tx.query(
        r#"do $$
declare t text;
begin
    for t in select c.relname from pg_class c join pg_attribute a on a.attrelid = c.oid and a.attname = 'tenant_id'
             where c.relnamespace = 'public'::regnamespace and c.relkind = 'r'
               and c.relname <> all (array[
                   'audit_log', 'auth_token', 'brand_asset',
                   'config_snapshot', 'document_reminder', 'domain_event', 'export_run',
                   'import_row', 'import_run', 'login_attempt', 'media', 'membership_status_change', 'message',
                   'notification_digest', 'oauth_client', 'oauth_token', 'party', 'person_merge',
                   'person_not_duplicate', 'recovery_code', 'safeguarding_report', 'tenant_profile',
                   'unsubscribe_token', 'webauthn_challenge', 'webhook_delivery', 'account_passkey',
                   'cash_closing', 'dunning_log', 'guardian_signature', 'oauth_grant', 'widget_origin'])
    loop
        execute format('create trigger audit after insert or delete or update on %I for each row execute function audit_row()', t);
    end loop;
end $$;"#,
    )
    .statement()
    .await?;

    // Il trigger `audit` su `account_passkey` (inserimenti e cancellazioni).
    tx.query(
        r#"create trigger audit
    after insert or delete
    on account_passkey
    for each row
    execute function audit_row();"#,
    )
    .statement()
    .await?;

    // Il trigger `audit` su `guardian_signature` (solo inserimenti).
    tx.query(
        r#"create trigger audit
    after insert
    on guardian_signature
    for each row
    execute function audit_row();"#,
    )
    .statement()
    .await?;

    // Il trigger `audit` su `dunning_log` (solo inserimenti).
    tx.query(
        r#"create trigger audit
    after insert
    on dunning_log
    for each row
    execute function audit_row();"#,
    )
    .statement()
    .await?;

    // Il trigger `audit` su `cash_closing` (solo inserimenti).
    tx.query(
        r#"create trigger audit
    after insert
    on cash_closing
    for each row
    execute function audit_row();"#,
    )
    .statement()
    .await?;

    // Il trigger `audit` su `widget_origin` (inserimenti e cancellazioni).
    tx.query(
        r#"create trigger audit
    after insert or delete
    on widget_origin
    for each row
    execute function audit_row();"#,
    )
    .statement()
    .await?;

    // Il trigger `audit` su `oauth_grant` (inserimenti, cancellazioni e revoche).
    tx.query(
        r#"create trigger audit
    after insert or delete or update of revoked_at
    on oauth_grant
    for each row
    execute function audit_row();"#,
    )
    .statement()
    .await?;

    // Uso degli schemi.
    tx.query(
        r#"grant usage on schema public, platform to app_user;"#,
    )
    .statement()
    .await?;

    // di norma l'applicazione legge e scrive tutto; le eccezioni tolgono qualcosa qui sotto
    tx.query(
        r#"grant select, insert, update, delete on all tables in schema public to app_user;"#,
    )
    .statement()
    .await?;

    // senza cancellazioni
    tx.query(
        r#"revoke delete on
    api_key, bank_transaction, booking, checkin_access, conduct_acceptance,
    document_request, enrollment_suspension, loan_request,
    notification_digest, oauth_grant, pass, payout_batch, practice, practice_type,
    prepaid_account, recovery_credit, safeguarding_officer, safeguarding_report,
    tenant_profile, webhook_delivery
    from app_user;"#,
    )
    .statement()
    .await?;

    // solo inserimenti
    tx.query(
        r#"revoke update, delete on
    audit_log, brand_asset, cash_closing, checkin, config_snapshot,
    consent, domain_event, dunning_log, guardian_signature, issued_document, oauth_client,
    prepaid_entry
    from app_user;"#,
    )
    .statement()
    .await?;

    // senza modifiche
    tx.query(
        r#"revoke update on
    absence_notice, booking_participant, offer_teacher, pass_use,
    space_occupation, widget_origin
    from app_user;"#,
    )
    .statement()
    .await?;

    // piattaforma: solo ciò che serve prima di conoscere l'ente o fra enti
    tx.query(
        r#"grant select on platform.legal_form, platform.operator, platform.revenue_nature, platform.tax_rule, platform.tenant to app_user;"#,
    )
    .statement()
    .await?;

    // `platform.tenant_key`: lettura e inserimento.
    tx.query(
        r#"grant select, insert on platform.tenant_key to app_user;"#,
    )
    .statement()
    .await?;

    // Piattaforma: lettura, inserimento e modifica.
    tx.query(
        r#"grant select, insert, update on platform.access_recovery, platform.email_suppression, platform.operator_session, platform.support_access, platform.webhook_event to app_user;"#,
    )
    .statement()
    .await?;

    // Piattaforma: lettura, inserimento e cancellazione.
    tx.query(
        r#"grant select, insert, delete on platform.login_failure, platform.sso_state, platform.webhook_pending to app_user;"#,
    )
    .statement()
    .await?;

    // Piattaforma: accesso completo.
    tx.query(
        r#"grant select, insert, update, delete on platform.rate_limit, platform.tenant_domain to app_user;"#,
    )
    .statement()
    .await?;

    // Le colonne di `platform.tenant` che l'applicazione può inserire.
    tx.query(
        r#"grant insert (slug, name, status, default_locale, dpa_accepted_at, dpa_version) on platform.tenant to app_user;"#,
    )
    .statement()
    .await?;

    // Le colonne di `platform.tenant` che l'applicazione può modificare.
    tx.query(
        r#"grant update (status, default_locale, locales, family_signup, hidden_modules) on platform.tenant to app_user;"#,
    )
    .statement()
    .await?;

    // Annullare un'operazione.
    tx.query(
        r#"grant execute on function undo_operation to app_user;"#,
    )
    .statement()
    .await?;

    // Unire due persone.
    tx.query(
        r#"grant execute on function merge_person_refs to app_user;"#,
    )
    .statement()
    .await?;

    // Cancellare i dati di una persona dall'audit.
    tx.query(
        r#"grant execute on function audit_forget_person to app_user;"#,
    )
    .statement()
    .await?;
    Ok(())
}

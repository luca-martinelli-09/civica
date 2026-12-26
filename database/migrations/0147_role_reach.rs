//! Portata dei ruoli limitati: vale per il permesso che si usa e non per l'insieme dei ruoli, e copre
//! anche fatture, bozze, preventivi, email dei documenti, rate, tutele e modifiche in massa.
//! Si può rilanciare.
use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    // SQL: funzione con CTE e array. È `app_reach` di 0011 coi soli ruoli che danno uno dei permessi:
    // un ruolo su tutto l'ente non toglie il limite ai permessi di un altro ruolo.
    tx.query(
        r#"create or replace function app_reach_for(perms text[]) returns text
    language sql stable
    as $$
    with me as (
        select a.id, a.person_id from account a
        where a.id = nullif(current_setting('app.account_id', true), '')::uuid),
    live as (
        select r.reach, ra.section_id, ra.standing_group_id
        from role_assignment ra join role r on r.tenant_id = ra.tenant_id and r.id = ra.role_id
        where ra.account_id = (select id from me)
          -- solo i ruoli che danno uno di questi permessi; senza elenco, tutti
          and (perms is null or (r.is_system and r.key = 'admin')
               or exists (select 1 from role_permission rp
                          where rp.tenant_id = r.tenant_id and rp.role_id = r.id and rp.permission = any(perms)))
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
        where person_id = (select person_id from me)
          and (valid_from is null or valid_from <= (now() at time zone 'Europe/Rome')::date) and (valid_to is null or valid_to >= (now() at time zone 'Europe/Rome')::date)),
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
        -- chi ha inserito lui, finché non è legato a niente: altrimenti una persona appena creata
        -- sparirebbe prima dell'iscrizione; dopo, conta il ruolo
        union select l.entity_id from audit_log l
        where l.entity = 'person' and l.action = 'create' and l.account_id = (select id from me)
          and (l.at > now() - interval '1 day' or not (
              exists (select 1 from enrollment x where x.person_id = l.entity_id)
              or exists (select 1 from membership x where x.person_id = l.entity_id)
              or exists (select 1 from engagement x where x.person_id = l.entity_id)
              or exists (select 1 from person_relationship x where x.person_id = l.entity_id)
              or exists (select 1 from standing_group_membership x where x.person_id = l.entity_id))))
    select case
        when (perms is null and not exists (select 1 from live)) or exists (select 1 from live where reach = 'all') then null
        else (select coalesce(array_agg(distinct x), '{}')::text from (
            select person_id as x from base
            union select g.guardian_id from guardianship g where g.ward_id in (select person_id from base)
            union select g.ward_id from guardianship g where g.guardian_id = (select person_id from me)
                and (g.valid_to is null or g.valid_to >= (now() at time zone 'Europe/Rome')::date)) v
            where x is not null)
    end
$$;"#,
    )
    .statement()
    .await?;
    // SQL: come sopra, con tutti i ruoli
    tx.query(
        r#"create or replace function app_reach() returns text
    language sql stable
    as $$ select app_reach_for(null) $$;"#,
    )
    .statement()
    .await?;

    // SQL: funzione usata dalle policy. Come `app_visible`, ma una riga senza persona (di
    // un'organizzazione) è solo di chi arriva a tutto l'ente.
    tx.query(
        r#"create or replace function app_reached(p uuid) returns boolean
    language sql stable
    as $$
    select case when coalesce(current_setting('app.reach', true), '') = '' then true
                else coalesce(p = any(current_setting('app.reach', true)::uuid[]), false) end
$$;"#,
    )
    .statement()
    .await?;

    // SQL: policy RLS restrittive; il `case` evita le sottoquery a chi arriva a tutto l'ente
    tx.query(
        r#"
drop policy if exists reach on charge;
create policy reach on charge as restrictive
    using (app_visible(person_id) and (organization_id is null or app_reached(null)))
    with check (app_visible(person_id) and (organization_id is null or app_reached(null)));

drop policy if exists reach on installment;
create policy reach on installment as restrictive
    using (case when app_reached(null) then true
                else exists (select 1 from charge c where c.tenant_id = installment.tenant_id and c.id = charge_id) end);

-- chi segue un allievo vede anche chi ha pagato per lui: senza, la rata sembrerebbe da pagare
drop policy if exists reach on payment;
create policy reach on payment as restrictive
    using (case when app_reached(null) then true
                when payer_organization_id is null and app_visible(payer_person_id) then true
                else exists (select 1 from payment_allocation a
                             join installment i on i.tenant_id = a.tenant_id and i.id = a.installment_id
                             where a.tenant_id = payment.tenant_id and a.payment_id = payment.id) end);

drop policy if exists reach on fiscal_document;
create policy reach on fiscal_document as restrictive
    using (case when app_reached(recipient_party_id) then true
                else exists (select 1 from payment p where p.tenant_id = fiscal_document.tenant_id and p.id = payment_id) end);

drop policy if exists reach on invoice_draft;
create policy reach on invoice_draft as restrictive using (app_reached(person_id));

drop policy if exists reach on estimate;
create policy reach on estimate as restrictive using (app_reached(person_id));

drop policy if exists reach on document_email;
create policy reach on document_email as restrictive
    using (case when app_reached(party_id) then true
                else exists (select 1 from fiscal_document d
                             where d.tenant_id = document_email.tenant_id and d.id = fiscal_document_id) end);

drop policy if exists reach on guardianship;
create policy reach on guardianship as restrictive
    using (app_visible(ward_id) or app_visible(guardian_id))
    with check (app_visible(ward_id) and app_visible(guardian_id));

-- le righe portano nomi e valori di tutte le persone toccate
drop policy if exists reach on bulk_change;
create policy reach on bulk_change as restrictive
    using (app_reached(null) or account_id = app_setting_uuid('app.account_id'));

-- i conti fra incassi e rate si fanno su tutte le righe, qualunque cosa veda chi incassa
create or replace function check_money_balance() returns trigger
    language plpgsql
    as $$
declare
    r record := new;
    reach text := coalesce(current_setting('app.reach', true), '');
begin
    perform set_config('app.reach', '', true);
    if (select coalesce(sum(amount_cents), 0) from payment_allocation
         where tenant_id = r.tenant_id and payment_id = r.payment_id)
     + (select coalesce(sum(amount_cents), 0) from refund
         where tenant_id = r.tenant_id and payment_id = r.payment_id)
     > (select amount_cents from payment where tenant_id = r.tenant_id and id = r.payment_id) then
        raise exception 'pagamento % allocato o rimborsato oltre il suo importo', r.payment_id
            using errcode = 'check_violation';
    end if;
    -- I tentativi falliti o annullati non occupano la rata: la famiglia deve poter ripagare.
    if tg_table_name = 'payment_allocation' then
        if (select coalesce(sum(pa.amount_cents), 0) from payment_allocation pa
            join payment p on p.tenant_id = pa.tenant_id and p.id = pa.payment_id
             where pa.tenant_id = r.tenant_id and pa.installment_id = r.installment_id
               and p.status not in ('failed', 'cancelled'))
         > (select amount_cents from installment where tenant_id = r.tenant_id and id = r.installment_id) then
            raise exception 'rata % coperta oltre il suo importo', r.installment_id
                using errcode = 'check_violation';
        end if;
    end if;
    perform set_config('app.reach', reach, true);
    return null;
end $$;
"#,
    )
    .unprepared()
    .await?;
    Ok(())
}

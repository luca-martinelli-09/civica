-- Allinea un database già creato ai ruoli Maestro e Direttore artistico: `app_reach` come nella
-- migrazione 0011, e i due ruoli del profilo banda in un ente che esiste già.
--
-- Solo con l'ok dell'utente e dopo un backup. Gira come `app_owner`, in una transazione; si può
-- rilanciare:
--   psql <OWNER_DATABASE_URL> -v ON_ERROR_STOP=1 -v ente=bandadisona -f ops/dev-db-teaching-roles.sql
\set ON_ERROR_STOP on
begin;

create or replace function app_reach() returns text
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
$$;

select set_config('app.tenant_id', id::text, true) from platform.tenant where slug = :'ente' \gset

insert into role (key, name_i18n, reach) values
    ('maestro', '{"it": "Maestro"}', 'own'),
    ('direttore-artistico', '{"it": "Direttore artistico"}', 'all')
on conflict (tenant_id, key) do update set reach = excluded.reach;

-- il vecchio maestro vedeva tutta l'anagrafica: i permessi diventano quelli del profilo
delete from role_permission
where role_id in (select id from role where key in ('maestro', 'direttore-artistico'));
insert into role_permission (role_id, permission)
select r.id, p.permission
from role r
join (values
    ('maestro', 'offer.read'), ('maestro', 'recovery.grant'),
    ('direttore-artistico', 'offer.read'), ('direttore-artistico', 'occurrence.record'),
    ('direttore-artistico', 'assignment.write'), ('direttore-artistico', 'recovery.grant')
) p (key, permission) on p.key = r.key;

select r.key, r.reach, array_agg(p.permission order by p.permission) as permissions
from role r join role_permission p on p.role_id = r.id
where r.key in ('maestro', 'direttore-artistico') group by r.key, r.reach;
commit;

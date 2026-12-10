-- Conteggi per ente delle tabelle che l'anagrafica unica tocca, da salvare prima e dopo ogni
-- fase e confrontare (diff). Nessun dato personale: solo numeri per ente e tabella.
--
--   docker exec -i gestionale-asd-laravel-db-1 psql -U postgres -d <database> -At -F' ' \
--     -f - < ops/anagrafica-unica/conteggi.sql > conteggi-prima.txt
--
-- Gira come superutente (la RLS non filtra) e conta per `tenant_id`, quindi non serve il contesto
-- dell'ente. Si ferma se una persona e un'organizzazione hanno lo stesso id: il supertipo `party`
-- usa gli id così come sono.
\set ON_ERROR_STOP on

do $$
declare dup int;
begin
    select count(*) into dup from person p join organization o on o.id = p.id;
    if dup > 0 then
        raise exception 'id in comune fra person e organization: %', dup;
    end if;
end $$;

create temp table conteggio (tabella text, tenant_id uuid, righe bigint);

do $$
declare t text;
begin
    -- le tabelle con una chiave verso person o organization, più le due anagrafiche e party se c'è
    for t in
        select distinct c.conrelid::regclass::text from pg_constraint c
        where c.contype = 'f' and c.confrelid in ('public.person'::regclass, 'public.organization'::regclass)
        union select 'person' union select 'organization'
        union select 'party' where to_regclass('public.party') is not null
    loop
        execute format('insert into conteggio select %L, tenant_id, count(*) from %s group by tenant_id', t, t);
    end loop;
end $$;

select coalesce(tn.slug, c.tenant_id::text) as ente, c.tabella, c.righe
from conteggio c left join platform.tenant tn on tn.id = c.tenant_id
order by 1, 2;

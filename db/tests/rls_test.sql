-- Ogni tabella con tenant_id ha la RLS accesa, forzata e con la policy dell'ente (0011): una
-- tabella nuova che se ne dimentica fa fallire il test, invece di mostrare i dati a tutti gli enti.
\set ON_ERROR_STOP on
do $$
declare
    missing text;
begin
    select string_agg(c.relname, ', ' order by c.relname) into missing
    from pg_class c join pg_attribute a on a.attrelid = c.oid and a.attname = 'tenant_id' and not a.attisdropped
    where c.relnamespace = 'public'::regnamespace and c.relkind = 'r'
      and not (c.relrowsecurity and c.relforcerowsecurity
               and exists (select 1 from pg_policy p where p.polrelid = c.oid and p.polname = 'tenant_isolation'));
    if missing is not null then
        raise exception 'tabelle di un ente senza isolamento: %', missing;
    end if;
    raise notice 'rls_test: tutte le tabelle degli enti sono isolate';
end $$;

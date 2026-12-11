-- Importa in banda-sona i consensi dati all'iscrizione nel vecchio gestionale (tabella Anagrafe).
--
-- Il modulo d'iscrizione del vecchio gestionale (register.php) aveva cinque spunte obbligatorie;
-- Anagrafe ne tiene la data (sempre quella dell'iscrizione). Abbinamento:
--   ConsensoPrivacy          -> privacy                  (tipo di sempre)
--   AutorizzazioneFoto       -> images                   (tipo di sempre)
--   ConsensoStatuto          -> statuto                  (tipo dell'ente, nuovo)
--   EsoneroResponsabilita    -> esonero-responsabilita   (tipo dell'ente, nuovo)
--   AutorizzazionePerMinori  -> uso-dati                 (tipo dell'ente, nuovo: «autorizzo la
--                               registrazione e l'utilizzo dei dati inseriti», per tutti)
-- Per ogni tipo nasce un'informativa «vecchio-gestionale» (it) dell'unica entità, col testo della
-- spunta, pubblicata alla prima iscrizione e già ritirata: il portale non la chiede, e i consensi
-- compaiono nella scheda della persona come versione precedente appena si pubblica l'informativa
-- in vigore di quel tipo. Ogni consenso: concesso, canale paper_import, alla data dell'iscrizione
-- (ora di Roma portata in UTC), dato dall'interessato (il tutore non è noto).
-- La persona si trova dal codice fiscale (l'anagrafica fu importata dalla stessa fonte); le righe
-- senza una persona sola restano fuori e si contano.
--
-- La fonte NON è nel repository (ha i codici fiscali): è un file generato dal dump MySQL che crea
-- la tabella temporanea fonte_anagrafe; va eseguito nella stessa sessione, prima di questo:
--   python3 -I fonte.py ~/Scaricati/bandadiswjsql.sql > fonte-banda.sql
--   psql "$OWNER_DATABASE_URL" -v ON_ERROR_STOP=1 -f fonte-banda.sql -f ops/banda-sona/consensi.sql
-- Una tabella temporanea non lascia dati personali nel database e sparisce a fine sessione.
--
-- Idempotente; annota in public.ops_banda_consensi ciò che inserisce, per il ritorno
-- (consensi-ritorno.sql).

begin;

select set_config('app.tenant_id', (select id::text from platform.tenant where slug = 'banda-sona'), true);

do $$
begin
    if to_regclass('pg_temp.fonte_anagrafe') is null then
        raise exception 'manca fonte_anagrafe: lanciare prima, nella stessa sessione, il file generato (vedi in cima)';
    end if;
    if (select count(*) from legal_entity) <> 1 then
        raise exception 'atteso un solo ente giuridico';
    end if;
end $$;

create table if not exists public.ops_banda_consensi (
    tbl text not null,
    row_id uuid not null,
    primary key (tbl, row_id)
);

create temp table mappa (kind text primary key, campo text not null, nome text, titolo text not null, testo text not null)
    on commit drop;
insert into mappa values
    ('privacy', 'privacy', null, 'Informativa sulla privacy (vecchio gestionale)',
     'Ho letto e accetto l''informativa sulla Privacy'),
    ('images', 'foto', null, 'Autorizzazione alle foto (vecchio gestionale)',
     'A titolo gratuito, senza limiti di tempo, anche ai senso degli artt. 10 e 320 del cod. civ. e degli articoli 96 e 97 legge 22.4.1941 n. 633, legge sul diritto d''autore, autorizzo il Corpo Bandistico di Sona alla pubblicazione e/o diffusione delle fotografie ritraenti l''iscritto, per le finalità strettamente connesse e strumentali alle attività bandistiche, autorizzando la conservazione delle foto stesse negli archivi dell''associazione'),
    ('statuto', 'statuto', 'Statuto', 'Statuto (vecchio gestionale)',
     'Ho letto e accetto lo statuto del Corpo Bandistico di Sona'),
    ('esonero-responsabilita', 'esonero', 'Esonero di responsabilità', 'Esonero di responsabilità (vecchio gestionale)',
     'Dichiaro di voler declinare ed esonerare gli organizzatori e tutti i collaboratori del Corpo Bandistico di Sona per le attività proposte, da ogni responsabilità civile e penale per infortuni e/o danneggiamenti di qualsiasi natura che dovessero verificarsi, nonché per lo smarrimento o furto di oggetti personali. Dichiaro che l''iscritto è idoneo fisicamente per partecipare alle attività previste dal programma, ed esoneriamo gli organizzatori e coloro che dirigeranno le suddette attività da ogni responsabilità'),
    ('uso-dati', 'dati', 'Registrazione e uso dei dati', 'Registrazione e uso dei dati (vecchio gestionale)',
     'Io sottoscritto genitore, o chi ne fa le veci, autorizzo, per soggetti minorenni, o, nel caso di soggetto maggiorenne, per il sottoscritto, la registrazione e l''utilizzo dei dati inseriti');

-- un atto per riga della fonte e tipo, con la persona se è una sola
create temp table atti on commit drop as
with f as (
    select f.cod_fiscale, m.kind,
           (case m.campo when 'privacy' then f.privacy when 'foto' then f.foto when 'statuto' then f.statuto
                         when 'esonero' then f.esonero else f.dati end at time zone 'Europe/Rome') at time zone 'UTC' as at
      from fonte_anagrafe f cross join mappa m
)
select f.*, (select min(p.id::text)::uuid from person p
              where upper(p.tax_code) = f.cod_fiscale and p.deleted_at is null and p.merged_into_person_id is null
             having count(*) = 1) as person_id
  from f where f.at is not null;

with k as (
    insert into consent_kind (code, name_i18n, required)
    select kind, jsonb_build_object('it', nome), false from mappa where nome is not null
    on conflict (tenant_id, code) do nothing returning id
)
insert into public.ops_banda_consensi select 'consent_kind', id from k;

with n as (
    insert into notice (legal_entity_id, kind, version, locale, title, body, published_at, retired_at)
    select (select id from legal_entity), m.kind, 'vecchio-gestionale', 'it', m.titolo,
           m.testo || E'\n\nTesto della spunta del modulo d''iscrizione del vecchio gestionale; il consenso è stato importato da lì.',
           (select min(at) from atti a where a.kind = m.kind), (now() at time zone 'utc')
      from mappa m
    on conflict (tenant_id, legal_entity_id, kind, version, locale) do nothing returning id
)
insert into public.ops_banda_consensi select 'notice', id from n;

with c as (
    insert into consent (person_id, notice_id, granted, recorded_at, channel)
    select a.person_id, n.id, true, a.at, 'paper_import'
      from atti a
      join notice n on n.kind = a.kind and n.version = 'vecchio-gestionale' and n.locale = 'it'
     where a.person_id is not null
       and not exists (select 1 from consent c where c.person_id = a.person_id and c.notice_id = n.id)
    returning id
)
insert into public.ops_banda_consensi select 'consent', id from c;

select a.kind,
       count(*) filter (where a.person_id is not null) as con_persona,
       count(*) filter (where a.person_id is null) as senza_persona,
       (select count(*) from consent c join notice n on n.id = c.notice_id
         where n.kind = a.kind and n.version = 'vecchio-gestionale') as consensi
  from atti a group by a.kind order by a.kind;

select tbl, count(*) as annotati from public.ops_banda_consensi group by tbl order by tbl;

commit;

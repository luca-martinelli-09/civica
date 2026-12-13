# Revisione del backend: ottimizzazioni e coerenza con lo standard Laravel Rust

Data: 13/12/2026. Cartella `gestionale-asd-laravel`, branch `integrazione` (commit 1a06449).
Revisione in sola lettura: nessun file del repository è stato toccato, nessuna query sul database.
Metro di paragone: `AGENTS.md`, le skill in `.agents/skills/` e l'audit `docs/audit-standard-laravel-rust.md` del 6/12.
I conteggi vengono da `grep` sui sorgenti (`src/`: 573 file, ~87.000 righe).

## In breve

Il backend è in buona salute: niente SQL injection trovate (le query composte usano solo parti fisse
o elenchi chiusi, l'OData lega tutti i valori con `bind`), RLS rispettata, errori uniformi, 460 test.
I margini veri sono nelle **prestazioni** (indici mancanti sulle chiavi esterne, alcune N+1 nel
portale, chiamate HTTP esterne senza timeout dentro la transazione della richiesta) e in una
**coerenza parziale con lo standard** (molto SQL negli handler, ~150 azioni fuori da CRUD, ora letta
con `Utc::now()` invece di `laravel::now()`, IVA in `f64`).

**Verdetto: da sistemare (nessun blocco critico di sicurezza), con 4 interventi ad alto rendimento.**

## Problemi da sistemare

| # | Dove | Problema | Gravità |
|---|------|----------|---------|
| 1 | `actions/stripe.rs:95, 122, 229`, `actions/sso.rs:130` | `reqwest::Client::new()` senza timeout. Queste chiamate girano dentro la transazione della richiesta (RLS): se Stripe o il fornitore SSO non rispondono, la richiesta resta appesa e tiene occupata una connessione del pool, senza limite. Nessun `statement_timeout` né `idle_in_transaction_session_timeout` impostato a livello di database. | 🟠 Alta |
| 2 | migrazioni (tutte) | ~230 chiavi esterne `(tenant_id, colonna)` su ~340 senza un indice che le copra. PostgreSQL non le indicizza da solo: le letture «di questa persona/iscrizione» e ogni `delete`/anonimizzazione del padre fanno una scansione della tabella figlia. Le più usate: `charge (enrollment_id)`, `booking (person_id)`, `card (person_id)`, `attendance (person_id)`, `occurrence (enrollment_id)`, `enrollment_option (offer_option_choice_id)` (usata nel conteggio dei posti di ogni scelta), `charge_adjustment (charge_id)`, `cash_entry (cash_account_id)`, `refund (payment_id)`, `pass_use (pass_id)`, `import_row (run_id)`, `membership (party_id)` (c'è solo l'indice parziale con `legal_entity_id` davanti). Elenco completo ricavabile con la query in fondo. | 🟠 Alta (cresce coi dati) |
| 3 | `actions/portal.rs:137`, `actions/offers.rs:142` | N+1 nel catalogo del portale famiglie: per ogni offerta una query delle opzioni, per ogni opzione una query delle scelte (con sottoquery di conteggio), più una query dei prezzi. Con 20 offerte da 3 opzioni sono ~100 query per una pagina pubblica. | 🟡 Media |
| 4 | `actions/invoices.rs:38, 469`; `price_rules.rs:210`; `staff.rs:119` | Aliquota IVA (`vat_rate: f64`) e percentuali in virgola mobile, confronti `!=` fra `f64`. Lo standard chiede `laravel::numeric::Decimal` per denaro e decimali esatti. Lo storno ha già una toppa (prova ±1 centesimo), segno che il problema si è già visto. | 🟡 Media |
| 5 | `actions/odata/mod.rs:81` | Dopo la query il tetto si toglie con `statement_timeout = '0'` (nessun limite) invece di tornare al valore di prima: se un giorno il ruolo avrà un timeout di default, l'esportazione lo spegnerà per il resto della richiesta. Meglio leggere `current_setting('statement_timeout')` prima e rimetterlo. | 🟢 Bassa |
| 6 | `actions/lists.rs:226-305` | `p.legal_entity_id.unwrap()`, `from.unwrap()`… protetti solo dall'elenco testuale `required` di ogni lista: se qualcuno aggiunge una lista e dimentica il filtro obbligatorio, l'API va in panic. Meglio `ok_or_else(|| invalid(...))?` sul posto. | 🟢 Bassa |
| 7 | handler di accesso (`sessions`, `magic_links`, `password_resets`, `signups`, `two_factor`, `account_invitations`, `passkey_logins`, `platform_sessions`, `oauth`) | Usano `laravel::http::Json<T>` invece di `crate::http::Valid<T>` (regola di `AGENTS.md`): il controllo JSON c'è, ma le regole `#[validate]` sui campi no. Oggi i campi non hanno regole, quindi email e password sono di lunghezza libera; bcrypt considera solo i primi 72 byte della password. | 🟢 Bassa |

## Ottimizzazioni consigliate

| # | Dove | Suggerimento | Categoria |
|---|------|--------------|-----------|
| 1 | `stripe.rs`, `sso.rs`, `webhooks.rs:211` | Un solo client HTTP condiviso (`LazyLock`, come in `pdf.rs`) con `timeout` e `connect_timeout`, oppure il client HTTP di Laravel (voce 9 dell'audit del 6/12, ancora aperta). Oggi ogni chiamata ricrea client e pool TLS. | Prestazioni |
| 2 | migrazioni | Una migrazione nuova con gli indici `(tenant_id, colonna)` sulle FK delle letture frequenti (elenco al punto 2). Quelle «chi l'ha creato» (`created_by_account_id`, `by_account_id`…) si possono lasciare senza. | Prestazioni |
| 3 | `portal.rs`, `offers.rs::options_of` | Caricare opzioni, scelte e prezzi di tutte le offerte in 3 query con `= any($1::uuid[])` e raggruppare in Rust; il conteggio `taken` con un `group by` unico invece della sottoquery per scelta. | Prestazioni |
| 4 | 46 chiamate `ensure_*` (es. `contact_logs::index` → `ensure_channels`) | Le liste predefinite si creano «al primo uso» anche nelle GET: ogni lettura fa un `insert … on conflict do nothing`. Crearle una volta alla registrazione dell'ente (`actions/register.rs`) o in un seeder, e togliere la scrittura dai percorsi di lettura. | Prestazioni / chiarezza |
| 5 | `project_tasks.rs:226` | Recapiti dei contatti letti uno per contatto: una sola query su `contact_point` con `person_id = any(...) or organization_id = any(...)`. | Prestazioni |
| 6 | chiamate esterne nelle richieste | Stripe (`fee_of` nel webhook, creazione checkout) e Gotenberg (5 handler PDF, timeout 40 s) girano con la transazione aperta. Dove possibile: preparare i dati, chiudere la transazione, poi chiamare; oppure spostare in un job. | Prestazioni |
| 7 | `stripe.rs:40` | HMAC-SHA256 scritto a mano (corretto, confronto a tempo costante): il crate `hmac` o le funzioni di firma di Laravel riducono il codice da mantenere. | Manutenibilità |

## Coerenza con lo standard Laravel Rust

| Regola | Stato | Dettaglio |
|---|---|---|
| RLS: query solo nella transazione dell'ente, mai `owner` per i dati | ✅ | `sql::owner()` usato in 10 punti, tutti per piattaforma/backup; `tenancy::begin` resta in 1 punto (già noto). Filtri `tenant_id = $` a mano: 9, da ricontrollare uno per uno ma sembrano join, non sostituti della RLS. |
| Corpo con `crate::http::Valid`, query con `crate::http::Query` | ⚠️ quasi | Eccezioni: gli handler di accesso al punto 7, `sso_dev.rs` (finto, ammesso). `request.json()` sempre preceduto da `require_json` ✅. |
| Date: niente `current_date`/`::date` sul `timestamp` | ✅ | Nessuna violazione trovata; le conversioni `at time zone` sono quelle prescritte. |
| Ora con `laravel::now()` | ❌ | 34 `Utc::now()`/`SystemTime::now()` contro 36 `laravel::now()`. I test non possono spostare il tempo (`app.travel`) su prenotazioni, rimborsi/cancellazioni, chiavi API, webhook, Stripe, 2FA. Conviene un `support::time::now_utc()` che parte da `laravel::now()`. |
| Handler sottili, logica in `actions/` | ⚠️ | 348 query SQL negli handler contro 170 in `actions/`. Handler grossi: `imports.rs` 1.035 righe, `enrollments.rs` 842, `project_tasks.rs` 596. |
| Le action non importano dagli handler | ❌ (2) | `actions/document_emails.rs:151` chiama `http::handlers::estimates::file`; `config_io.rs:27` importa `http::handlers::terms`. Spostare quelle funzioni in `actions/`. |
| Risorse CRUD, sotto-risorse invece di verbi | ⚠️ | 467 azioni CRUD, 147 con altri nomi (`export`, `end`, `verify`, `pdf`, `confirm`, `upsert`, `update_status`, `restore`, `decide`, `accept`, `undo`…). Molte sono già sotto-risorse ben fatte (`trashed_persons`, `membership_renewals`); le altre si possono convertire poco alla volta quando si tocca il file. |
| Modelli e builder prima dell'SQL | ⚠️ | 89 modelli, ma 556 query a mano e 216 `FromRow`. 476 hanno il commento `// SQL:` che spiega perché, 80 no; 12 sono CRUD banali che il builder fa già (es. `exports.rs:58, 81`, `media.rs:275, 369`, `home.rs:185`, `practices.rs:271`). |
| Variabili d'ambiente lette in un punto | ⚠️ | 14 `env::var` sparsi (`stripe.rs`, `webhooks.rs`, `email_bounces.rs`, `schedule.rs`, `crypto.rs`…): raccoglierle nella configurazione caricata in `app.rs`. |
| Denaro senza `f64` | ⚠️ | Importi in centesimi `i64` ✅; aliquote e percentuali in `f64` ❌ (punto 4). |
| Nessun `unwrap` raggiungibile da input | ✅ quasi | 63 `expect` fuori dai test, quasi tutti invarianti vere (date fisse, JSON di tipi nostri); restano gli `unwrap` di `lists.rs` (punto 6). |

## Cosa va bene

- Nessuna SQL injection: `query_built` riceve solo frammenti costanti; l'ordinamento passa da un elenco chiuso (`ledger::movement_order`); il compilatore OData lega ogni letterale e ha un test apposta.
- OData con limite di righe (`MAX_ROWS` 50.000) e tetto di tempo di 20 s.
- Firma dei webhook Stripe con tolleranza sul tempo e confronto a tempo costante; tempo costante anche nel controllo password per email inesistenti.
- Migrazioni col builder e nomi di vincoli espliciti, come deciso; `0012`/`0013` con le macro del framework.
- Conversioni di fuso fatte bene anche nella notte del cambio d'ora (`bookings.rs:236`, `offer_occurrences.rs:155`).
- Errori uniformi `{"error":{"code","detail"}}` e contratto OpenAPI verificato byte per byte.

## Ordine consigliato

1. Timeout sui client HTTP (Stripe, SSO) e `statement_timeout`/`idle_in_transaction_session_timeout` sul ruolo `app_user`. Poco codice, toglie il rischio di blocchi.
2. Migrazione con gli indici sulle FK più lette.
3. N+1 del portale e dei contatti delle attività.
4. `laravel::now()` al posto di `Utc::now()`, e aliquote in `Decimal`.
5. Poi, quando si tocca il file: SQL degli handler in `actions/`, verbi in sotto-risorse, `env::var` in configurazione.

## Query per l'elenco esatto delle FK senza indice

Da lanciare sul database (sola lettura):

```sql
select c.conrelid::regclass as tabella, c.conname as vincolo,
       array_agg(a.attname order by k.n) as colonne
from pg_constraint c
cross join lateral unnest(c.conkey) with ordinality k(attnum, n)
join pg_attribute a on a.attrelid = c.conrelid and a.attnum = k.attnum
where c.contype = 'f'
  and not exists (
    select 1 from pg_index i
    where i.indrelid = c.conrelid
      and (i.indkey::int2[])[0:cardinality(c.conkey) - 1] @> c.conkey
      and (i.indkey::int2[])[0:cardinality(c.conkey) - 1] <@ c.conkey)
group by 1, 2 order by 1, 2;
```

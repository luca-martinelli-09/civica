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

## Stato

Lavoro del 13/12/2026 sul branch `revisione-backend` (da `integrazione`), un commit per punto.
Verifiche a ogni passo: `clippy -D warnings`, `fmt`, contratto OpenAPI confrontato byte per byte,
test d'integrazione (database `gestionale_test_rev`).

| # | Punto | Stato |
|---|-------|-------|
| 1 | Timeout HTTP | ✅ Stripe e SSO col client HTTP di Laravel (30 s, 10 s per la connessione); i webhook tengono il loro client (IP fissati contro il DNS rebinding) con `connect_timeout` di 5 s. |
| 2 | Tetti di tempo sul database | ✅ `statement_timeout = 30s` e `idle_in_transaction_session_timeout = 60s` nell'SQL d'avvio delle connessioni dell'app (`app.rs`): `app_owner` non può fare `alter role`. Le connessioni del proprietario (migrazioni, comandi) restano senza. L'OData rimette il valore di prima. |
| 3 | Indici sulle FK | ✅ Migrazione `0100_indici_delle_chiavi_esterne`: 192 indici `(tenant_id, colonna)` su 102 tabelle. Esclusi «chi l'ha creato» (`*_by_account_id`, `*_by_person_id`), le FK verso la piattaforma e le tre composite a tre colonne. Applicata a `gestionale` dopo il backup (vedi `ops/gestionale-da-applicare.md`). |
| 4 | N+1 | ✅ Catalogo del portale: opzioni, scelte e posti presi di tutte le offerte in 2 query (`options_of_many`) più una per i prezzi. Recapiti dei contatti delle cose da fare in una query. |
| 5 | `ensure_*` fuori dalle GET | ✅ Le liste predefinite nascono con l'ente (`actions::tenant_defaults::create`, chiamata da registrazione e seeder); tolte da tutte le letture. Per gli enti già esistenti il comando idempotente `tenants:defaults`, applicato a `gestionale` dopo un backup (vedi `ops/gestionale-da-applicare.md`). |
| 6 | `laravel::now()` | ✅ `support::time::now_utc()` al posto di tutti gli `Utc::now()` fuori dai test; il passo del TOTP da `laravel::now()`. Resta `SystemTime::now()` nella pulizia dei media, apposta: si confronta con la data di modifica dei file. |
| 7 | Aliquote e percentuali in `Decimal` | ✅ IVA, maggiorazioni, more, ritenute e compensi orari con `laravel::numeric::Decimal` e arrotondamento al centesimo (`support::money`, con test). Nel contratto l'aliquota resta un numero JSON: nessun cambio per il web. |
| 8 | `lists.rs` senza `unwrap` | ✅ Filtro obbligatorio mancante = 400 `export.invalid`, non più panic. |
| 9 | Accesso con `Valid` | ✅ Gli 8 handler di accesso usano `crate::http::Valid` con lunghezze massime (email 254, password di accesso 1024, nuove password 200 caratteri e al massimo 72 byte, nuovo errore `auth.password_too_long` tradotto in it/en/de). La registrazione OAuth della RFC resta sul suo `Json` (eccezione). Il contratto cambia solo nella descrizione della password: `openapi.json` e `schema.d.ts` rigenerati. |
| 10 | Action che importano dagli handler | ✅ Preventivi in `actions::estimates`, etichette dei termini in `models::term_label`. |
| 11 | `env::var` in configurazione | ✅ Segreto dei rimbalzi email e webhook verso IP privati in `AppState` (letti una volta all'avvio); i test non toccano più l'ambiente. Restano letture all'avvio nei caricatori di configurazione (SMTP, `TRUST_PROXY`, chiave maestra, backup, Stripe e SSO `from_env`, comandi): sono già il «punto unico» di ciascun servizio. |
| 12 | HMAC | ✅ Crate `hmac`. |
| 13 | SQL negli handler | ✅ per gli handler indicati. L'import guidato è in `actions::imports` (handler da 1.037 a 250 righe), assegnati e contatti delle cose da fare in `actions::tasks`; con il branch `revisione-backend-2` anche iscrizioni (`actions::enrollment_views`, handler da 844 a 60 righe), riconciliazione bancaria (`actions::bank_statements`), chiusure di cassa (`actions::cash_closings`) e letture delle prenotazioni (`actions::booking_lists`): gli handler autorizzano e chiamano l'action. Query banali passate al builder (file dei media, anonimizzazione, addebiti dell'iscrizione, conteggi dell'ente); commento `// SQL:` sulle 49 query che non spiegavano il perché (le altre ~36 del conteggio iniziale avevano già un commento a inizio funzione). I tre esempi di `exports.rs`, `home.rs` e `practices.rs` restano SQL: leggono array `jsonb` che il builder non decodifica, ed è scritto nel commento. Resta: l'SQL degli altri handler (i più carichi: `platform_operators`, `enrollment_transfers`, `platform_tenants`, `home`, `access_recoveries`, `two_factor`) e i ~145 verbi fuori da CRUD da trasformare in sotto-risorse, che cambierebbero percorsi e `operationId` del contratto e le chiamate del web. |

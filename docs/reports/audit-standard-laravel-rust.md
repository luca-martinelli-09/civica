# Audit: dove il codice fa a mano ciò che Laravel Rust 0.1.4 dà già

Data: 6/12/2026. Audit in sola lettura (nessuna modifica al codice, nessuna migrazione eseguita,
nessuna connessione al database). Fonti: la documentazione del framework installato
(`~/.cargo/registry/src/index.crates.io-*/laravel-rust-0.1.4/docs/`), il sorgente del crate
`laravel-rust-database-0.1.4` dove la documentazione tace, le skill in `.agents/skills/`,
`AGENTS.md` e il diario `docs/migrazione-laravel.md` (le righe citate sono quelle del file al
6/12/2026). I conteggi vengono da `grep` sui sorgenti: sono esatti per le istruzioni SQL in testa
di riga, approssimati (indicati con ~) dove dipendono dalla forma del testo.

## Stato al 6/12/2026, dopo il piano «standard di Laravel Rust»

Il resto del documento è l'inventario di partenza, lasciato com'era. Della lista della sezione 4:

| # | Stato |
|---|---|
| 1 | fatto: `src/mail.rs` tolto |
| 2 | fatto: `laravel::db::is_unique_violation`/`is_foreign_key_violation`; resta `sql::constraint` (nome del vincolo) |
| 3, 4 | fatti: `tests/it/schema.rs`; `db/test.sh`, `db/tests/` e il job `db` della CI tolti |
| 5, 15 | superati dalla scelta dell'utente: migrazioni col builder, SQL solo per sicurezza e vincoli dentro i `.rs` (nessun `.sql`), tipi dello standard; il database di sviluppo si converte con `ops/dev-db-standard.sql` |
| 6 | fatto: connessione `owner` di Laravel (`sql::owner()`) per comandi e backup |
| 7 | fatto: seeder `dev` ed `examples` in `database/seeders/` |
| 8 | fatto: factory e `tenancy::run` nei test; `tenancy::begin` resta in 4 punti (3 in `fuso.rs`, 1 in `offerte.rs` che scrive come `owner`) |
| 10 | fatto: `backup-all` nello scheduler con `BACKUP_DIR` (e `BACKUP_KEEP_DAYS`); senza cartella il compito non c'è |
| 9, 11, 12, 13, 14 | restano per il piano successivo (rischio alto: client HTTP e webhook, Context e configurazione, limiti di frequenza, middleware, `RequestGuard`) |

Nota A: `trust_proxies` non è più `"*"`. I proxy fidati sono gli indirizzi di `TRUST_PROXY` (mai
`*`), e `tenancy::client_ip` è `request.ip()` di Laravel: limiti, audit e `sessions.ip_address`
hanno lo stesso IP, che il client non sceglie.

Legenda delle categorie:

- **(a)** già uno strato sottile sopra il framework;
- **(b)** duplica una funzione del framework e si potrebbe sostituire;
- **(c)** il framework non ha un equivalente: il codice nostro è legittimo;
- **(d)** scelta deliberata registrata nel diario (citata).

## In breve

| Area | Quanto | Esito |
|---|---|---|
| Migrazioni in SQL | 11 file `.sql` (0001–0011, 4.171 righe) + 0014 (4 righe), ognuno con un `.rs` di 7 righe | Lo standard ammette SQL nelle migrazioni; lo schema builder non può esprimere la gran parte dello schema (vedi 1.2): conversione sconsigliata |
| Tabelle | 192 | 64 esprimibili per intero col builder; 112 hanno colonne `timestamptz`, che il builder non sa creare |
| Oggetti senza equivalente nel builder | 25 funzioni, 18 trigger espliciti + uno d'audit per tabella dell'ente, 1 policy esplicita + 2 cicli `do` di policy, 15 `grant`/`revoke` in 0011, 2 estensioni, 1 schema, 1 vista, 2 vincoli di esclusione | Restano SQL in ogni caso |
| Seeding | 2 comandi su misura (`seed-dev`, `seed-examples`) con un pool sqlx proprio; 0 `#[seeder]`; 1 factory su 86 modelli | Convertibile in parte |
| Infrastruttura (21 moduli esaminati) | (a) prevalente: `jobs`, `schedule`, `files`, `delivery`, `events`, `smtp`, `sql`; (b) intero o in parte: `mail.rs` (file morto), limiti di `guard.rs`, `pdf.rs` e gli altri `reqwest`, `owner_pool()` di `commands.rs`/`backup.rs`, `CLIENT_IP` e `begin*` di `tenancy.rs`, 2 helper di `sql.rs`; (c)/(d): `crypto`, `pagination`, `i18n`, `templates`, `tenancy`, `auth`, `levels`, `forms`, `backup` | Dettaglio in sezione 3 |
| `sqlx::` diretto | 122 file in `src/` (131 `derive(sqlx::FromRow)`), 47 file di test (~267 query sqlx) | Quasi tutto (d) |

## 1. Migrazioni

### 1.1 Come sono fatte ora

- `database/migrations/0001…0011_*.rs` e `0014_permessi_laravel.rs`: 7 righe ciascuno,
  `tx.query(include_str!("….sql")).unprepared()`.
- `0012_code.rs` (`laravel::queue::tables!()`), `0013_cache.rs` (`laravel::cache::tables!()`):
  già standard (migrations.md § Framework tables).
- `0015_sessioni.rs`: schema builder più un `grant`. Non usa `laravel::session::table!()` perché
  `user_id` deve essere uuid: giustificato nel commento del file.

Diario, riga 18: «migrazioni di Laravel in `database/migrations`: ogni `.rs` esegue il suo `.sql`
così com'è (`unprepared`)». È una descrizione, non una motivazione; `AGENTS.md` ripete la
convenzione. La motivazione di fatto sta nella sezione 1.2.

Lo standard non vieta l'SQL: migrations.md § Introduction, «Each migration is a Rust file in
`database/migrations` that changes your schema with the schema builder or with SQL»; § Supporting
several databases usa `tx.query(sql).statement()`. La differenza dallo standard è solo che l'SQL sta
in un file a parte invece che nel `.rs`.

### 1.2 Che cosa sa fare lo schema builder (schema.md, verificato nel sorgente)

| Funzione | Builder | Dove | Usata nello schema |
|---|---|---|---|
| Tabelle, colonne, `text`, `jsonb`, `uuid`, `bytea` (`binary`), `numeric(p,s)` (`decimal`), `char(n)` | sì | schema.md § Column types | ovunque |
| Tabelle in un altro schema (`platform.tenant`) | sì, ma **non documentato**: `TableName::parse` divide su `.` (`laravel-rust-database/src/db/identifier.rs`) | sorgente | 18 tabelle in 0001 |
| Default `uuidv7()`, `app_tenant()`, `now()`, `'{}'::jsonb` | sì, con `db::raw!` | schema.md § Defaults | quasi ogni tabella (`default app_tenant()` in 173) |
| `timestamptz` | **no**: `timestamp` diventa `timestamp(6) without time zone` su PostgreSQL (`compile.rs`, ramo `Type::Timestamp`); c'è solo `time_tz` | sorgente | ~179 colonne in 112 tabelle |
| Array (`text[]`, `uuid[]`, `integer[]`, `timestamp[]`) | **no** (nessun tipo array) | schema.md § Column types | 27 tabelle |
| `inet` | **no** (`ip_address` è `varchar(45)`) | schema.md | ~6 occorrenze (colonne e funzioni) |
| `tstzrange`, `interval` | **no** | — | 0006 (2 colonne), 0004/0005/0007 (interval) |
| PK e FK composte | sì: `primary([..])`, `foreign([..]).references(t, [..])` | schema.md § Foreign keys | 334 FK `(tenant_id, …)` |
| `on delete set null (colonna)` (solo una colonna della FK composta) | **no**: `null_on_delete()` annulla tutte le colonne, quindi anche `tenant_id` | schema.md § Foreign keys | 5 (0003, 0007 ×3, 0008) |
| `check` | sì, anche con `db::raw!` (le regex `~` passano da lì) | schema.md § Check constraints, queries.md § Raw expressions | ~447 controlli, ~61 con regex |
| `unique … nulls not distinct` | **no** | — | 3 (0002, 0004 ×2) |
| Indici parziali (`where`) | **no** | `IndexDefinition` ha solo `name`, `language`, `algorithm`, `online`, `lock` | 38 |
| Indici su espressione (`lower(…)`, `coalesce(…)`, trigrammi) | **no** (`algorithm("gin")` sì, ma non l'opclass `gin_trgm_ops`) | idem | 7 |
| Ordine `desc` nelle colonne di un indice | **no** | idem | 8 |
| Vincoli di esclusione (`exclude using gist`) | **no** | — | 2 (0006, 0007) |
| FK `deferrable` | sì (`.deferrable()`, `.initially_deferred()`) | schema.md § Turning foreign key checks off | 0 FK; i 2 `deferrable` dello schema sono *constraint trigger* (0005), che restano SQL |
| Colonne generate | sì (`stored_as`, `virtual_as`) | schema.md § Generated columns | 1 identità (`audit_log.id`), il builder fa `bigserial` |
| Viste (`security_invoker`) | **no** (solo `has_view`) | schema.md § Inspecting | 1 (`installment_status`) |
| Funzioni, trigger, RLS e policy, `grant`/`revoke`, ruoli, schemi, estensioni, domini, blocchi `do` | **no** | — | sezione 1.3 |

Conseguenza: tradurre una tabella col builder cambierebbe i tipi (le colonne `timestamptz`
diventerebbero `timestamp without time zone`, con il fuso `Europe/Rome` impostato in ogni
transazione dell'ente: gli istanti scritti da `now()` e quelli scritti da Laravel in UTC non
sarebbero più confrontabili) oppure richiederebbe una coda SQL per quasi ogni tabella.

### 1.3 Conteggi per file

Colonne: tabelle (di cui esprimibili per intero col builder / con `timestamptz` / con array / con
altro non esprimibile: range, `inet`, `interval`, esclusione, `nulls not distinct`, `set null (col)`,
identità), funzioni, trigger, policy, `grant`+`revoke`, indici fuori tabella (parziali / su
espressione), altro.

| File | Righe | Tabelle | Espr. / tstz / array / altro | Funz. | Trigger | Policy | Grant+revoke | Indici (parz./espr.) | Altro |
|---|---|---|---|---|---|---|---|---|---|
| 0001_piattaforma | 280 | 18 | 2 / 15 / 3 / 2 | 5 | 0 | 0 | 0 | 6 (2/0) | 2 estensioni (`btree_gist`, `pg_trgm`), schema `platform`, 3 `insert` di dati di riferimento (20 righe) |
| 0002_ente_e_accessi | 447 | 29 | 7 / 20 / 5 / 5 | 0 | 1 | 0 | 0 | 13 (4/1) | 4 FK aggiunte dopo (`alter table`), 1 `nulls not distinct`, 1 identità |
| 0003_persone | 666 | 31 | 13 / 15 / 4 / 2 | 2 | 1 | 0 | 0 | 25 (9/4) | 3 FK dopo, 1 `set null (col)` |
| 0004_soci_e_offerte | 505 | 24 | 10 / 9 / 4 / 4 | 0 | 0 | 0 | 0 | 11 (5/0) | 3 FK dopo, 2 `nulls not distinct` |
| 0005_economia | 612 | 27 | 14 / 12 / 2 / 0 | 5 | 5 (2 *constraint trigger* differiti) | 0 | 0 | 12 (6/1) | 10 FK dopo, 1 vista |
| 0006_spazi_e_prenotazioni | 291 | 14 | 3 / 10 / 4 / 2 | 0 | 0 | 0 | 0 | 7 (4/0) | 1 esclusione, 2 `tstzrange` |
| 0007_attivita_e_registro | 117 | 5 | 1 / 4 / 0 / 2 | 0 | 0 | 0 | 0 | 4 (0/0) | 1 esclusione, 3 `set null (col)` |
| 0008_organi_e_staff | 386 | 22 | 9 / 11 / 2 / 0 | 0 | 0 | 0 | 0 | 10 (5/1) | 2 FK dopo, 1 `set null (col)` |
| 0009_inventario | 183 | 9 | 3 / 6 / 2 / 0 | 0 | 0 | 0 | 0 | 5 (2/0) | 1 FK dopo |
| 0010_comunicazioni_e_dati | 344 | 13 | 2 / 10 / 1 / 0 | 5 | 4 | 0 | 0 | 4 (1/0) | 1 FK dopo |
| 0011_isolamento_e_audit | 340 | 0 | — | 8 | 7 espliciti + 1 per ogni tabella dell'ente (ciclo `do`) | 1 esplicita + `tenant_isolation` su ogni tabella con `tenant_id` + `reach` su 31 tabelle (2 cicli `do`) | 12 + 3 | 0 | 3 blocchi `do`, RLS `enable`/`force` per ogni tabella |
| 0014_permessi_laravel | 4 | 0 | — | 0 | 0 | 0 | 2 | 0 | — |
| **Totale** | **4.175** | **192** | **64 / 112 / 27 / 17** | **25** | **18 + 1 per tabella** | **1 + 2 cicli** | **14 + 3** (+1 in 0015) | **97 (38/7)** | 26 FK aggiunte dopo, 3 `nulls not distinct`, 5 `set null (col)`, 2 esclusioni, 1 vista |

Nota: «esprimibili per intero» conta le tabelle senza tipi o vincoli non supportati; anche queste
hanno spesso indici parziali e restano soggette a RLS, audit e permessi in SQL (0011).

### 1.4 `db/init/00-ruoli.sql` (15 righe)

Crea i ruoli `app_owner` e `app_user`, il database dei test, il proprietario dello schema `public`
e `grant set on parameter session_replication_role`. Sono oggetti del cluster, che una migrazione
eseguita da `app_owner` non può creare: **(c)**. `migrate --force` sa creare un database mancante
(migrations.md § Creating a missing database), ma solo se l'utente ha il permesso e senza ruoli né
proprietà dello schema: non sostituisce il file. La CI lo usa (`.github/workflows/ci.yml`, passo
«Ruoli del database»).

### 1.5 `db/tests/*.sql` e `db/test.sh`

| File | Righe | Controlli | Che cosa verifica |
|---|---|---|---|
| `rls_test.sql` | 17 | 1 | ogni tabella con `tenant_id` ha RLS accesa, forzata e la policy `tenant_isolation` |
| `nucleo_test.sql` | 175 | 33 | senza ente non si vede né si scrive nulla; vincoli e trigger del nucleo (soldi differiti) per SQLSTATE |
| `audit_test.sql` | 98 | 20 | audit automatico (solo colonne cambiate, segreti oscurati), registro immutabile, eventi di dominio, isolamento dell'audit |

Sono ancora usati: job `db` della CI (`db/test.sh`), `README.md`, `docs/schema-dati.md`. Diario,
righe 81-82: «i test SQL (`db/test.sh`) passano (3/12/2026; salta i permessi sulle tabelle di
Laravel, che crea `migrate`)».

`db/test.sh` non passa da `migrate`: manda a `psql` i `database/migrations/*.sql` uno per uno, salta
0014 e ignora 0012, 0013 e 0015. È quindi un secondo modo di costruire lo schema, che diverge da
quello vero e che **si rompe appena una migrazione smette di essere un `.sql`**.

Equivalente standard: test d'integrazione `#[laravel::test]` in `tests/it/` (testing.md § Testing
the database), con lo schema costruito da `migrate` come fanno già gli altri test
(`tests/it/common::migrate`). In Rust c'è copertura parziale (`isolamento_orm.rs` per «senza ente
niente», `audit_eventi.rs` per un caso d'audit); il controllo di `rls_test.sql` (RLS forzata su ogni
tabella) non ha un gemello in Rust. Categoria **(b)**: vanno portati in `tests/it/`, ed è il
prerequisito di qualsiasi intervento sulle migrazioni.

### 1.6 Alternative standard per le migrazioni

1. **Tenere l'SQL** (consigliato), registrando la scelta nel diario: lo standard ammette SQL nelle
   migrazioni e lo schema non è esprimibile col builder (1.2). Facoltativo e cosmetico: portare
   `0014_permessi_laravel.sql` dentro il suo `.rs` come `0015` (`tx.query(…)`).
2. **Builder per le tabelle e `tx.query(…).statement()` per il resto**: sforzo alto, rischio alto
   (tipi cambiati, 45 indici e 3 vincoli da riscrivere in SQL comunque, RLS e audit da rifare per
   ogni tabella). Sconsigliato per le tabelle esistenti; per le tabelle nuove il builder si può
   usare dove i tipi lo consentono, con `timestamptz`, array, RLS, policy e audit in SQL nello
   stesso `.rs`.
3. **`schema:dump`** (migrations.md § Squashing migrations): il modo standard di avere uno schema
   di base in SQL (`database/schema/<connessione>-schema.sql`, caricato da `migrate` e
   `migrate:fresh`). Le migrazioni compattate del 7/11 sono di fatto uno «squash» fatto a mano.
   Contro: serve `pg_dump`/`psql` nel container e in produzione, si perdono i commenti in italiano
   dello schema, e non si sposa con la regola «in sviluppo si correggono sul posto».

Qualsiasi conversione che riscriva le migrazioni già eseguite richiede di ricostruire il database
di sviluppo `gestionale`, che contiene dati reali (`AGENTS.md`, § Dati): `migrate:fresh` cancella
tutte le tabelle. **Rischio alto.**

## 2. Seeding e dati di partenza

| Cosa | Dove | Righe | Come funziona | Equivalente standard | Cat. | Diario |
|---|---|---|---|---|---|---|
| `seed-dev` | `src/commands.rs` → `src/seed.rs::tenant_with_account` | 20 + 75 | comando su misura; apre un `PgPool` sqlx da `OWNER_DATABASE_URL` (non la connessione `owner` di Laravel già configurata in `app.rs`), `set_config('app.tenant_id')` a mano, `insert … on conflict` in SQL | `#[seeder] dev` in `database/seeders/`, `db:seed dev --database owner` (seeding.md § Writing seeders, § Choosing a connection); `create!`/`upsert` dei modelli dentro `tenancy::run` | (b) | (d) r. 130: «Restano su sqlx diretto solo i comandi della piattaforma con la connessione `owner` (seed, esempi, backup)» |
| `tenant_with_account` nei test | `tests/it/common/mod.rs::setup_with` | — | ogni test crea due enti con questa funzione e due `PgPool` nuovi | `app.seed(…)`/`seed_once` (testing.md § Seeding the database); ma senza `refresh_database` (vedi sotto) resta una funzione normale | (d) | r. 135: «**Test e `refresh_database`**: non adottato, per scelta.» |
| `seed-examples` | `src/commands.rs` + `src/examples.rs` | 45 + 289 | crea i quattro enti `esempio-*` chiamando l'API dentro il processo (attivazione, persone, soci, iscrizione, ricevuta); poi spegne la 2FA con sqlx come `owner` | un seeder potrebbe chiamare la stessa `examples::build`, ma ha bisogno del router dell'`Application`, che un `#[seeder]` non riceve come argomento (da verificare) | (c) per la costruzione via API, (b) per il pool sqlx | r. 130 (come sopra) |
| `operator-add` | `src/commands.rs` | 25 | comando con argomenti e password da ambiente, `insert … on conflict` | comando della console (già standard, console.md); solo il pool sqlx proprio è (b) | (a)/(b) | r. 130 |
| `files:from-database` | `src/commands.rs` | 55 | comando una tantum, già sulla connessione di Laravel | — | (a) | r. 259-261 |
| Dati di riferimento nelle migrazioni | `0001_piattaforma.sql` | 3 `insert`, 20 righe (`legal_form` 7, `revenue_nature` 9, `tax_rule` 4) | SQL nella migrazione | **conforme**: seeding.md § Seeders you can run again, «Required reference data that your application depends on before handling requests belongs in a migration» | (a) | — |
| Dati iniziali di ogni ente (ruolo `admin`, elenchi creati una volta) | attivazione (`actions::signups`), `seed.rs` | — | creati a runtime alla nascita dell'ente | nessuno: sono per ente, non per database | (c) | r. 172, 390-391 |
| Factory | `src/models/person.rs` | 1 su 86 modelli | i test preparano i dati con ~267 query sqlx dirette (174 `query_scalar`, 68 `query`, 25 `query_as`) e 89 `tenancy::begin*` su pool propri | `#[factory]` nello stesso file del modello (factories.md; skill `database-and-models` e `testing-laravel-rust-apps`) | (b) | (d) r. 130-131: «… e alcuni test che preparano i dati»; r. 141-142 dice che i test usano «factory, `tenancy::run` per preparare e leggere i dati», ma `tenancy::begin` (pool sqlx) resta in 89 punti |

Vincoli per un seeder standard: `db:seed` gira in una sola transazione sulla connessione scelta
(seeding.md § Running seeders); con `--database owner` la RLS forzata vale anche per `app_owner`,
quindi il seeder deve impostare `app.tenant_id` (con `tenancy::run`, che però usa la connessione
predefinita fuori dalla transazione del seeder: da verificare che `--database owner` la faccia
diventare `owner`, come dice la documentazione). Tocca il gancio della RLS, ma solo per dati di
sviluppo: **rischio medio**.

## 3. Altra infrastruttura

| Modulo | Righe | Cosa fa | Equivalente nel framework | Cat. | Diario | Note |
|---|---|---|---|---|---|---|
| `src/smtp.rs` | 67 | `laravel::mail::Transport` su lettre | nessun SMTP nel framework: mail.md § Introduction, «Laravel does not bundle an SMTP transport out of the box», e § Writing a transport | (a)/(c) | (d) r. 35: «**SMTP**: `src/smtp.rs` implementa `laravel::mail::Transport` su lettre.» | estensione documentata; nulla da fare |
| `src/mail.rs` | 52 | enum `Mailer { Laravel, Log }` | mailer `log` di Laravel (mail.md § Mailers) | (b) | — | **file morto**: non è dichiarato in `src/lib.rs` (nessun `mod mail`), quindi non compila né serve. Da cancellare |
| `src/delivery.rs` | 134 | `TenantEmail` è un `Mailable`; `send_message` compone e spedisce con `laravel::mail::to` | Mailable (mail.md § Writing mailables) | (a) | r. 198-199 | la composizione dai modelli dell'ente è (c) |
| `src/messages.rs` | 146 | storico `message`, soppressioni, preferenze, poi il job | Notifications (notifications.md) coprirebbero l'invio, non lo storico per persona, la soppressione dei rimbalzi e le preferenze per categoria | (c) | r. 193-197 | — |
| `src/jobs.rs` | 74 | tre `#[job]` con `Queueable` e il middleware `in_tenant` | code di Laravel (queues.md) | (a) | r. 193-197 | — |
| `src/schedule.rs` | 181 | `#[schedule::tasks]` con 16 compiti, `without_overlapping` sulla cache `database` | scheduler (scheduling.md) | (a) | r. 205-208 | `backup-all` gira da cron esterno («Si lancia ogni notte», commento in `commands.rs`); potrebbe essere `schedule.command("backup-all …").daily()` (scheduling.md) |
| `src/files.rs` | 40 | `laravel::storage` con cifratura per ente e `db::after_commit` | filesystem (filesystem.md) | (a) | r. 247-252 | la cifratura è (d), vedi `crypto.rs` |
| `src/crypto.rs` | 201 | AES-GCM con chiave dati per ente cifrata da `MASTER_KEY`; firma dei link delle prenotazioni | `Encrypted<T>` e `encrypt` con `APP_KEY` (encryption.md); `url::signed_route` (urls.md § Signed URLs) | (d) per la cifratura; (c) per i link | r. 148-151: «`Encrypted<T>` di Laravel cifra con `APP_KEY`, una chiave sola; … Non è compatibile: resta `crypto.rs`.» | i link firmati legano ente+uso+codice e puntano alle pagine del web, non a una rotta dell'API: `signed_route` firmerebbe l'URL dell'API con `APP_KEY`. Il confronto in tempo costante è scritto a mano (poche righe) |
| `src/pagination.rs` | 66 | `PageQuery` (già `#[laravel::query]`) e `Page<T>` (`items`, `total`, `page`, `per_page`) | `paginate()` (pagination.md) | (c) | — (non nel diario) | il JSON del paginatore di Laravel ha un'altra forma: cambierebbe il contratto, che `AGENTS.md` vuole identico |
| `src/i18n.rs` | 113 | testi Fluent `locales/*.ftl` per email e documenti | nessun modulo di traduzione nella documentazione 0.1.4 | (c) | — | — |
| `src/templates.rs` (+ `layouts.rs`) | 159 (+253) | MiniJinja in ambiente ristretto (carburante, niente `include`), modelli nel database | viste di Laravel (views.md, templates.md): file su disco, non modelli per ente né sandbox | (d) | r. 37-38: «**Modelli MiniJinja dal database con versioni**: invariati (…); le viste di Laravel non servono.» | — |
| `src/events.rs` | 25 | `insert` in `domain_event` col query builder | eventi di Laravel (events.md): in memoria, non un registro persistente nella transazione | (a)/(c) | r. 200-201: «le consegne le crea il database (trigger su eventi e prenotazioni), che non può accodare un job di Laravel.» | — |
| `src/guard.rs`, intestazioni | 30 | `nosniff`, `SAMEORIGIN`, `no-store`, `Referrer-Policy`, HSTS | `SecurityHeaders` (middleware.md § Security headers) dà solo i primi due | (d) | r. 48-50: «`SecurityHeaders` (le nostre intestazioni sono in `guard.rs`)» | — |
| `src/guard.rs`, limiti per IP | ~110 | tabella `LIMITS`, contatori in `platform.rate_limit` con `sql::query_outside`, pulizia oraria | `Throttle` e `laravel::rate_limit` (rate-limiting.md), contatori nella cache `database` | (b) | r. 129: «`sql::query_outside` per i contatori dei limiti di frequenza»; r. 447-448; r. 691-694 (barre finali) | **rischio alto**, vedi nota A. Ci sono altri due contatori fatti a mano: finestra per chiave in `api_key` (`actions/api_keys.rs`) e `guard::hit` per i token MCP (`mcp.rs`) |
| `src/backup.rs` | 294 | backup/ripristino per ente in sqlx, `session_replication_role = replica` | nessuno | (c) | r. 130 | usa un `PgPool` proprio invece della connessione `owner` di Laravel (`db::connection_for::<Postgres>("owner")` e `acquire()`, database.md § Native SQLx access): (b) per il pool |
| `src/pdf.rs` | 89 | POST multipart a Gotenberg con `reqwest` | client HTTP di Laravel con `attach` e `client::fake()` nei test (http-client.md § Attaching files, § Testing) | (b) | — | anche `actions/stripe.rs` (3 `reqwest::Client::new()` per chiamata, senza pool), `actions/sso.rs` (trait `CodeExchange` scritto per sostituirlo nei test) e `actions/webhooks.rs` (blocco degli indirizzi privati con `resolve_to_addrs`, ottenibile con `configure_transport`, § Transport options) |
| `src/tenancy.rs` | 441 | ente dal dominio, transazione della richiesta con `set_config`, `run`/`run_by`, `act_as`, `CLIENT_IP` (task-local), `begin*` su pool sqlx | nessun aggancio RLS nel framework | (c)/(d) | r. 26-30: «**RLS con FORCE**: nessun aggancio nel framework. Resta il nostro codice (`tenancy.rs`)»; r. 98-104 | `CLIENT_IP` duplica il Context di Laravel (context.md § Adding to the context): (b) piccolo. `begin`/`begin_as`/`begin_by` (pool sqlx proprio) duplicano `run`/`run_by` e servono solo ai test: (b). `client_ip` è (d), r. 51-52 |
| `src/sql.rs` | 180 | `query`, `query_outside`, `query_built` su `default_connection_for::<Postgres>()`; `Fetch`; `savepoint` con `db::transaction`; helper degli errori | `db::query!`, `db::is_unique_violation`, `db::is_foreign_key_violation` (database.md § Handling errors), savepoint con `db::transaction` annidata (§ Transactions) | (a), con 2 helper (b) | r. 116-131: «le ~1300 query sqlx sono passate, con un convertitore meccanico, al modulo `sql`» | `is_unique_violation` e `is_foreign_key_violation` rifanno quelli di `laravel::db`; `constraint()` (nome del vincolo) non ha equivalente. Le `sql::query` sono oggi **403** (il diario, r. 456-457, ne conta 381), 393 con il commento `// SQL:` |
| `src/auth.rs` | 292 | `CurrentAccount` sopra `Auth<Account>` e la sessione di Laravel; bcrypt con `laravel::hash`; verifica argon2 di prima; `Operator` con cookie e tabella propri; token casuali con hash | autenticazione, hashing (authentication.md, hashing.md) | (a) per sessione e hash; (d) per il resto | r. 218-221 (argon2); r. 237-241: «**Non adottati**: `Passwords<User>` … e la verifica dell'email di Laravel mandano email loro …» e «Gli operatori della piattaforma hanno la loro sessione (`platform.operator_session`)» | la motivazione su `Passwords<User>` è in parte superata (`send_reset_link_with` accetta un mailable nostro, passwords.md § Customizing the reset email), ma i token stanno nella cache per email e la stessa email esiste in più enti (test `stessa_email_in_due_enti_sono_due_account`): non convertire. Chiavi API e token MCP potrebbero essere un `RequestGuard` (authentication.md § Stateless authentication): (b), rischio alto perché aprono la transazione dell'ente |
| `src/levels.rs` | 206 | risolutore dei livelli di configurazione (piattaforma → … → offerta) | nessuno | (c) | — | — |
| `src/forms.rs` | 301 | moduli di partecipazione definiti dall'ente: controllo e pulizia delle risposte | regole dinamiche con `ValidatesRequest::rules` (validation.md § Adding rules from the request) coprirebbero il controllo, non la normalizzazione (telefono, minuscole) né l'uso fuori dalle richieste | (c) | — | — |
| `src/commands.rs` | 278 | comandi della console con `#[command]`; `owner_pool()` sqlx | console (console.md) | (a) per i comandi, (b) per `owner_pool()` | r. 130 | la connessione `owner` è già registrata in `app.rs` (`add_connection("owner", …)`) |
| `src/lib.rs` (`AppState::from_env`) | ~40 | 10 variabili lette con `std::env::var` | sezioni di configurazione tipizzate (configuration.md § Your own configuration sections) | (b) | — | valore basso |
| Middleware `guard::headers`, `guard::limit`, `tenancy::resolve_tenant` | — | funzioni axum avvolte con `layer(axum::middleware::from_fn(…))` | `#[middleware]` (middleware.md § Defining middleware), già usato in `jobs.rs` | (b) | r. 14 (adattatore axum) | `resolve_tenant` apre la transazione dell'ente: **rischio alto** |
| `crate::http::Valid<T>`, `Query<T>` | 102 | `Valid` di Laravel più il controllo del `Content-Type`; `Query` severa | `Valid`, `#[laravel::query]` | (d) | r. 674-681 e 687-691 | — |
| `error.rs`, `support/time`, `routes!` per utoipa | 833, —, — | formato degli errori dell'API, chrono ↔ jiff, contratto OpenAPI | — | (d) | r. 105-109; r. 113-115; r. 31-32 | — |
| `sqlx::` diretto | 122 file in `src/` | 131 `derive(sqlx::FromRow)` per le righe di `sql::query`; esecuzione diretta solo in `seed.rs`, `commands.rs`, `backup.rs` e `tenancy::begin_by` | `db::FromRow` con `db::query!` (database.md § Mapping rows to structs) | (d) | r. 116-131 | le `FromRow` di sqlx sono il canale previsto (database.md § Native SQLx access); convertirle è lavoro meccanico senza guadagno funzionale |

**Nota A (limiti di frequenza e IP).** `app.rs` fa `trust_proxies(["*"])` con il commento «Laravel
non lo usa per nulla». Secondo middleware.md § Trusting proxies, con `"*"` l'IP di Laravel è il
**primo** indirizzo di `X-Forwarded-For`, che sceglie il client; `tenancy::client_ip` prende
l'**ultimo**, aggiunto dal proxy. Laravel invece l'IP lo usa: la sessione salva `request.ip()` nella
colonna `sessions.ip_address` (`laravel-rust-http/src/session/store.rs`), che oggi nessuno legge.
Passare a `Throttle` senza prima restringere `trust_proxies` agli indirizzi del proxy renderebbe i
limiti aggirabili cambiando l'intestazione. Inoltre la cache `database` partecipa alla transazione
attiva (database.md § Transactions): un contatore toccato dentro la transazione dell'ente si
annullerebbe con una risposta d'errore, il problema che `sql::query_outside` risolve oggi.

## 4. Lista delle conversioni, per valore rispetto a sforzo e rischio

Rischio **alto** = tocca la RLS, il gancio dell'ente o l'isolamento fra enti, o la sicurezza.

| # | Conversione | Valore | Sforzo | Rischio |
|---|---|---|---|---|
| 1 | Cancellare `src/mail.rs` (non compilato) | basso, ma gratis | minimo | nessuno |
| 2 | `sql::is_unique_violation`/`is_foreign_key_violation` → `laravel::db::is_*` | basso | minimo | basso |
| 3 | Portare `db/tests/rls_test.sql` in un test Rust (`tests/it/`) che legge `pg_class`/`pg_policy` | **alto**: protegge l'isolamento con lo schema vero di `migrate` | basso | basso (solo test) — riguarda la RLS ma la verifica soltanto |
| 4 | Portare `nucleo_test.sql` (33 controlli) e `audit_test.sql` (20) in `tests/it/`, poi togliere `db/test.sh` e il job `db` della CI | alto: un solo modo di costruire lo schema; prerequisito di ogni cambio alle migrazioni | medio | basso (solo test) |
| 5 | Registrare nel diario la scelta delle migrazioni in SQL, con i motivi di 1.2; opzionale: `0014` dentro il suo `.rs` | medio (chiude la domanda) | minimo | nessuno |
| 6 | Comandi, seed e backup sulla connessione `owner` di Laravel invece di `owner_pool()` (`db::connection_for::<Postgres>("owner")`, `acquire()` dove serve sqlx) | medio | basso | medio: `backup.rs` usa `session_replication_role` e la transazione deve restare una |
| 7 | `seed-dev` come `#[seeder]` in `database/seeders/` (`db:seed dev --database owner`); `tenant_with_account` resta una funzione per i test; `seed-examples` resta comando finché un seeder non ha il router | medio (standard) | medio | **alto**: scrive impostando `app.tenant_id` a mano (solo dati di sviluppo) |
| 8 | Factory per i modelli che i test creano più spesso, al posto delle ~267 query sqlx e dei 89 `tenancy::begin*` nei test | medio (stile delle skill) | alto | medio: `begin*` imposta l'ente per la RLS, va sostituito con `tenancy::run` |
| 9 | Client HTTP di Laravel al posto di `reqwest` in `pdf.rs`, `stripe.rs`, `sso.rs` (via il trait `CodeExchange`), `webhooks.rs` | medio (`client::fake()` nei test, pool condiviso) | medio | medio; **alto** per `webhooks.rs` (protezione dagli indirizzi privati da rifare con `configure_transport`) |
| 10 | `backup-all` nello scheduler (`schedule.command`) invece del cron esterno | basso | minimo | basso |
| 11 | `CLIENT_IP` nel Context di Laravel; `AppState` da una sezione di configurazione | basso | basso | medio: l'IP finisce nell'audit con `app.ip` |
| 12 | Limiti per IP, finestra delle chiavi API e limite MCP con `laravel::rate_limit`/`Throttle` | medio (meno codice, toglie `platform.rate_limit` e un compito orario) | medio | **alto**: prima restringere `trust_proxies`, poi tenere i contatori fuori dalla transazione dell'ente (nota A) |
| 13 | Middleware axum (`from_fn`) → `#[middleware]` | basso | medio | basso per `guard`; **alto** per `resolve_tenant` |
| 14 | Chiavi API e token MCP come `RequestGuard` | basso | medio | **alto**: aprono la transazione dell'ente |
| 15 | Migrazioni col builder (opzione 2 di 1.6) | basso | alto | **alto**: tipi cambiati, RLS e audit da rifare, ricostruzione del database con dati reali |
| — | Non convertire: cifratura per ente, modelli MiniJinja, i18n Fluent, paginazione, `Passwords<User>`/verifica email, `refresh_database`, `Valid`/`Query` nostri, messaggi in uscita, livelli, moduli | — | — | `Passwords<User>` e `refresh_database` toccherebbero l'isolamento fra enti |

Fuori dalle conversioni, da sapere: `sessions.ip_address` può contenere un indirizzo scelto dal
client, per via di `trust_proxies(["*"])` (nota A); oggi non lo legge nessuno.

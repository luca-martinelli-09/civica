# Tutto allo standard di Laravel Rust (tranne la sicurezza del database)

Data: 6/12/2026. Stato: bozza da approvare.
Inventario di partenza: `docs/audit-standard-laravel-rust.md`.

## Perché

Il backend è passato da axum a Laravel Rust, ma alcune parti fanno ancora a mano ciò che il
framework dà già:
- lo schema vive in file `.sql` eseguiti così come sono;
- i dati di sviluppo nascono da comandi propri con un pool sqlx proprio;
- i test SQL di `db/tests/` girano fuori da cargo.

L'utente vuole un codice che segua lo standard di Laravel Rust, così chi lo legge (persone e
agenti) trova le cose dove la documentazione del framework dice che stanno.

## Obiettivi

1. **Nessun file `.sql` nelle migrazioni.**
   - Ogni migrazione è un `.rs` che usa lo schema builder (`tx.schema()`).
   - L'SQL resta solo per ciò che il builder non può esprimere ed è *sicurezza del database*:
     isolamento fra enti, portata dei ruoli limitati, audit, permessi dei ruoli del database.
   - Quell'SQL sta dentro lo stesso `.rs`, come `tx.query(...).statement()`.
2. **Tipi dello standard.**
   - Le date-ora diventano `timestamp` in UTC (convenzione di Laravel), non più `timestamptz`.
   - Gli array diventano `jsonb`.
   - Gli indirizzi IP diventano testo (`ip_address`).
   - I tipi che il builder non conosce si rimodellano come spiegato al punto 3 del disegno.
3. **Seeder.** I dati di sviluppo nascono da `#[seeder]` in `database/seeders/` con `db:seed`, sulla
   connessione `owner` di Laravel.
4. **Test.**
   - I controlli di `db/tests/*.sql` diventano test Rust in `tests/it/`.
   - `db/test.sh` e il job `db` della CI spariscono.
   - I test preparano i dati con factory (`#[factory]`) dove oggi usano query sqlx dirette.
5. **Pulizia dall'inventario.**
   - Via `src/mail.rs`, che non viene compilato.
   - Via i doppioni di `laravel::db::is_unique_violation` / `is_foreign_key_violation` in `sql.rs`.
   - Comandi e backup sulla connessione `owner` di Laravel invece di un pool sqlx proprio.
   - `backup-all` nello scheduler.
6. **Un solo IP del client.** I limiti e l'audit usano già `tenancy::client_ip`, che legge
   l'ultimo `X-Forwarded-For` dietro `TRUST_PROXY` e non si falsifica. Laravel invece, con
   `trust_proxies(["*"])`, prende il primo, falsificabile, ma lo usa solo per
   `sessions.ip_address`, che nessuno legge. `trust_proxies` si allinea a `TRUST_PROXY`, così
   `request.ip()` e `client_ip` coincidono. *Correzione dopo la verifica: non è una falla
   sfruttabile oggi.*

## Non obiettivi (fase successiva, piano a parte)

- Limiti di frequenza con `Throttle` / `rate_limit`.
- Client HTTP di Laravel al posto di `reqwest`, compresa la protezione dei webhook dagli indirizzi
  privati.
- Middleware axum → `#[middleware]`.
- Chiavi API e token MCP come `RequestGuard`.

Toccano l'isolamento fra enti o la sicurezza delle richieste e vanno pianificati da soli, con
questo lavoro già chiuso.

## Anti-obiettivi

- **Separare gli enti nel codice al posto della RLS.** È scartato dall'utente il 6/12/2026: Laravel
  Rust non ha scope globali né multi-tenancy, quindi sarebbe codice a mano su circa 1.100 query.
- **Perdere o spostare dati veri** nel database di sviluppo `gestionale`, che contiene i dati di
  `banda-sona`, anche di minori.
- **Cambiare il contratto dell'API.** `web/src/lib/api/openapi.json` resta identico byte per byte.
  Se un tipo di data cambia solo nel database, il JSON non cambia.
- **Indebolire un vincolo.** Ogni regola che oggi il database garantisce anche con richieste
  simultanee resta garantita.

## Vincoli

- Laravel Rust 0.1.4. Prima di usare un'API si legge la sua documentazione nella versione
  installata.
- PostgreSQL con FORCE RLS: le regole di `AGENTS.md` restano tutte.
- **Nomi di vincoli e indici invariati** (eccezione: il builder non sa dare un nome alle chiavi
  primarie, e le 4 chiamate `activity*_pkey` sulle tabelle `offer*` prendono il nome predefinito;
  nessun codice le usa). `sql::constraint(&e)` e `error::laravel_response`
  traducono gli errori di vincolo in codici dell'API proprio dal nome. Col builder si passa sempre
  `.name(..)` o il nome della `check`.
- **Nomi dei file di migrazione invariati.** Laravel ricorda le migrazioni eseguite per nome, senza
  impronta. Il database di sviluppo non le riesegue e si aggiorna a mano.
- In sviluppo le migrazioni si correggono sul posto, senza migrazioni di rimozione (scelta
  dell'utente del 7/11/2026).

## Approcci considerati

1. **Tenere l'SQL nei `.sql` e registrare la scelta nel diario.** Scartato: è proprio ciò che
   l'utente non vuole.
2. **Spostare l'SQL dentro i `.rs` così com'è.** Niente rischio, ma lo schema resta SQL: lo stile
   cambia poco. Scartato dall'utente.
3. **Builder ovunque, SQL solo per la sicurezza, tipi dello standard.** Scelto dall'utente il
   6/12/2026 («Sì, tieni la RLS»).
4. **Separazione fra enti nel codice.** Scartato (vedi anti-obiettivi).

## Il disegno

### 1. Cosa resta SQL (dentro i `.rs`)

Resta SQL solo ciò che serve a isolamento, portata, audit e permessi:
- `create schema platform`, le estensioni, `alter default privileges`;
- le funzioni usate da policy, RLS e audit: `app_tenant`, `app_visible`, `app_reach`, `app_ip`,
  `audit_row`, `audit_forget_person`, `contact_log_reachable` e le altre che le policy chiamano;
- i blocchi `do` che attivano e forzano la RLS, creano `tenant_isolation` e `reach` e mettono il
  trigger `audit` su ogni tabella dell'ente;
- `grant` / `revoke`.

Tutto il resto di `0011_isolamento_e_audit` resta com'è nel contenuto, spostato nel `.rs`.

`db/init/00-ruoli.sql` crea i ruoli `app_owner` / `app_user` all'avvio del container Postgres. Non
è una migrazione e resta: è configurazione del servizio, come `docker-compose.yml`.

### 2. Tabelle col builder

- Le tabelle si scrivono col builder:
  - chiavi composte `primary([..])` / `foreign([..]).references(..)` con i nomi attuali;
  - `check` con il nome attuale, anche con `db::raw!` per le regex;
  - default con `db::raw!("uuidv7()")`, `db::raw!("app_tenant()")`.
- Le tabelle di `platform.*` si creano col nome qualificato. Funziona ma non è documentato: va
  verificato al primo passo.
- I commenti in italiano dello schema restano commenti Rust accanto alla definizione.

### 3. Tipi che cambiano

- **`timestamptz` → `timestamp` (UTC) per gli istanti; `date_time` del builder (ora locale,
  senza fuso) per le colonne che già oggi sono «ora locale Europe/Rome»:** `dtstart` (0004, 0007) e
  `exdates` (0004, che diventa `jsonb`). Due significati, due tipi, come prevede schema.md.
- **`timestamptz` → `timestamp` (UTC), dettagli.**
  - La transazione dell'ente non imposta più `timezone = 'Europe/Rome'`: il database lavora in UTC
    come Laravel.
  - Il giorno italiano si calcola in modo esplicito: `tenancy::today()` resta, e l'SQL che usa
    `current_date` o `now()::date` per «oggi in Italia» passa a `(now() at time zone 'Europe/Rome')::date`
    o riceve la data da Rust.
  - I default `now()` diventano `db::raw!("(now() at time zone 'utc')")` o le colonne di Laravel
    (`timestamps()`, dove i nomi coincidono).
  - Ogni confronto fra una colonna e `now()` nell'SQL va rivisto: circa 300 occorrenze di date
    nell'SQL di `src/`.
  - Su una colonna `timestamp`, `col at time zone 'Europe/Rome'` fa la conversione opposta:
    diventa `(col at time zone 'UTC') at time zone 'Europe/Rome'`. Lo stesso vale per `col::date`
    quando vuole il giorno italiano. Esempi trovati: checkin.rs:33, register.rs:183 e 236,
    holidays.rs:22, booking_flow.rs:643, il trigger di 0005:552, membership.rs:96,
    price_rules.rs:160, asset_loans.rs:380.
  - Le righe lette con `sql::query` e sqlx in `DateTime<Utc>` non si decodificano più da
    `timestamp`: 38 strutture in 37 file. Passano a `NaiveDateTime`, convertita in UTC in
    `support::time`, o ai tipi di Laravel.
  - Niente `timestamps()` del builder dove `created_at` è `not null`: crea colonne nullable.
  - I modelli usano già `laravel::time` e il contratto chrono: il JSON resta in UTC con la `Z`.
- **Array → `jsonb`** (27 tabelle). I campi dei modelli diventano `db::Json<Vec<T>>`. L'SQL con
  `= any(..)`, `unnest`, `@>` passa alle funzioni `jsonb`.
- **`inet` → `ip_address`** (testo).
- **`interval` → interi con l'unità nel nome**, secondo cosa misurano (scelta del coordinatore):
  - `membership_type.duration` → `duration_months`, che è anche il campo che l'API espone già;
  - gli scostamenti di `membership_status_rule` → `…_months` + `…_days`;
  - `assignment.duration` → `duration_minutes`.
- **`tstzrange` → due colonne `starts_at` / `ends_at`.** Il vincolo di esclusione di 0007:35
  passa da `tstzrange` a `tsrange`: su colonne `timestamp` l'altra espressione non è immutabile.

### 4. Vincoli che il builder non sa fare

**Decisione dell'utente da prendere** (vedi «Domande aperte»). Sono:
- indici unici parziali (`unique … where`) e `nulls not distinct`: 38 indici parziali, 3
  `nulls not distinct`;
- indici su espressione, per esempio `lower(name)` e i trigrammi;
- i 2 vincoli di esclusione (`exclude using gist`), che impediscono prenotazioni e lezioni
  sovrapposte;
- i 2 *constraint trigger* di 0005;
- la vista `installment_status`;
- le 5 chiavi esterne con `on delete set null (colonna)`.

Proposta: restano SQL nel `.rs`, come la sicurezza. Il motivo è lo stesso: sono garanzie del
database che il codice da solo non dà con richieste simultanee. Gli indici non unici su espressione
o con `desc` diventano invece indici normali del builder dove non servono a un vincolo.

### 5. Database di sviluppo

- Si prepara uno script di conversione dei tipi:
  - `alter column … type timestamp using col at time zone 'UTC'`;
  - array → `to_jsonb(col)`;
  - `inet` → testo;
  - `interval` → minuti;
  - range → due colonne.
- Si prova su una copia ripristinata dal backup. Poi si confronta lo schema della copia con quello
  creato da zero dalle migrazioni nuove: deve coincidere, salvo l'ordine delle colonne.
- Poi si applica al database vero dopo un backup, sempre con l'ok dell'utente. È il procedimento
  del 6/12/2026 (`storage/backup-dev/`).

### 6. Seeder, factory, test

- **`seed-dev` → `#[seeder] dev`** in `database/seeders/`, con `db:seed dev --database owner`.
  - `--database owner` diventa la connessione predefinita, ma il seeder gira in una transazione
    sola, e `tenancy::run` ne apre un'altra fuori (`outside_transaction`), che non vede la riga
    dell'ente appena inserita.
  - Scelta del coordinatore: ogni ente si crea e si riempie nella sua transazione, con
    `tenancy::run` e scritture idempotenti. Il seeder non è tutto-o-niente, ma sono solo dati di
    sviluppo. Il gancio della RLS non si tocca.
  - `seed-examples` diventa un seeder se un `#[seeder]` può raggiungere il router dell'applicazione,
    altrimenti resta comando ma sulla connessione `owner` di Laravel.
- **Test.** `rls_test.sql` (FORCE RLS su ogni tabella, policy presenti), `nucleo_test.sql` e
  `audit_test.sql` diventano test in `tests/it/`. Leggono il catalogo del database costruito dalle
  migrazioni.
- **Factory** per i modelli che i test creano più spesso. Le query sqlx dirette e i
  `tenancy::begin*` nei test lasciano il posto a factory e `tenancy::run`.

### 7. Verifica

Ogni passo chiude con:
- la suite completa;
- clippy `-D warnings` e fmt;
- il contratto identico;
- `npm --prefix web run check`.

I passi sullo schema aggiungono il confronto fra lo schema costruito da zero e quello atteso.
Atteso significa: identico a prima, salvo i tipi cambiati apposta e l'ordine delle colonne.

## Cosa resta a chi costruisce

- L'ordine dei passi: prima i test SQL in Rust, che fanno da rete, poi una migrazione alla volta.
- Come dividere i 300 punti dell'SQL con le date.
- Quali factory servono per prime.

## Domande aperte (per l'utente)

1. I vincoli del punto 4 (unici parziali, esclusioni, constraint trigger, vista, `set null` su una
   colonna) restano SQL dentro i `.rs` come garanzie del database? In alternativa li togliamo e
   le regole vanno nel codice, ma con richieste simultanee non sono più garantite.
2. **File salvati prima del cambio.** I file di backup degli enti (`backup.rs`), le esportazioni
   dei dati di una persona, dell'ente e della configurazione (`config_io.rs`) contengono date con
   fuso, intervalli, range e array.
   - Dopo il cambio dei tipi, un vecchio file ripristinato sposterebbe gli orari di 1-2 ore senza
     errori, e gli intervalli darebbero errore.
   - Proposta: taglio netto. I file fatti prima non si importano più nella nuova versione: si usa
     il dump completo del database per tornare indietro. Non c'è ancora produzione.
   - In alternativa si scrive un convertitore dei vecchi file, con una versione del formato.

# Gestionale ASD — backend Laravel Rust

API JSON multi-ente (`/api`) su Laravel Rust 0.1.4, con il frontend SvelteKit separato in `web/`
(niente Inertia). Il diario del passaggio da axum è in `docs/laravel-migration.md`: leggerlo
prima di toccare un'area, e tenerlo aggiornato.

## Struttura

- `src/app.rs` — configurazione dell'applicazione: migrazioni, rotte, middleware, errori, servizi, lavori periodici.
- `src/routes/api.rs` — l'elenco delle rotte, `routes!(persons::index, persons::store)`; il meccanismo
  (registrazione in Laravel e nel contratto OpenAPI di utoipa, `operationId` = `risorsa.azione`) è in `src/routes/mod.rs`.
- `src/http/handlers/<risorsa>.rs` — gli handler, uno per risorsa, con le azioni `index`, `show`,
  `store`, `update`, `destroy` (o un verbo chiaro); input con `crate::http::Valid<T>`, query con
  `crate::http::Query<T>` (severa: un valore che non si legge è un 400), parametri con `Params<T>` o il binding del modello, stato con `Inject<AppState>`.
- `src/actions/<dominio>.rs` — la logica usata da più handler, job, comandi o test; non importa dagli handler.
- `src/models/` — i modelli (`#[model]`), con la loro policy e factory nello stesso file.
- `src/<modulo>.rs` — i moduli che non sono handler: auth, tenancy, job, consegna, crypto, sql, permessi…
- `src/tenancy.rs` — l'ente della richiesta e il gancio della RLS (vedi sotto).
- `src/support/` — valori condivisi (conversioni di date fra modelli e contratto).
- `database/migrations/` — le migrazioni, solo `.rs` con lo schema builder (`tx.schema()`), nomi di
  vincoli e indici sempre espliciti. Restano SQL, come `tx.query(..).statement()` nello stesso `.rs`
  con un commento: RLS, policy, audit, `grant`/`revoke`, funzioni e trigger, indici parziali, su
  espressione o con `desc`, `nulls not distinct`, vincoli di esclusione, constraint trigger, la
  vista `installment_status`, le FK con `on delete set null (colonna)`. Tipi dello standard:
  istanti `timestamp` in UTC (ora locale solo per `dtstart`), array come `jsonb`, IP come testo,
  durate in interi con l'unità nel nome, periodi in due colonne. In sviluppo si correggono sul
  posto, niente migrazioni di rimozione; il database di sviluppo si allinea a mano con
  uno script in `ops/` (esempi in git: `git show 49e40c4:ops/dev-db-media.sql`), con un backup e l'ok dell'utente; applicato, lo script si toglie.
  Una copia del database con gli stessi enti non va mai fatta girare con `ops/dev.sh` né
  `schedule:work`, a meno che non abbia la sua cartella dei file: la pulizia notturna dei media
  cancella dal disco condiviso (`storage/app/private/enti`) ciò che la sua tabella `media` non elenca.
- `database/seeders/` — i seeder di sviluppo: `dev` (enti `ente-a`/`ente-b`) ed `examples` (enti
  `esempio-*`).
- `docs/reports/` — i resoconti datati (`work-…`, `…-review-…`, `verification-…`); in `docs/` restano i documenti da tenere aggiornati.
- `tests/it/` — test d'integrazione (`#[laravel::test]`), uno per area.
- `web/` — le pagine (SvelteKit + shadcn-svelte); i tipi dell'API vengono da `web/src/lib/api/openapi.json`.

## Regole che il framework non dà

- **Isolamento per ente (FORCE RLS)**. Ogni query deve girare in una transazione con
  `app.tenant_id` (e `app.reach`, `app.account_id` quando c'è un account): fuori, la RLS non mostra
  nulla e rifiuta le scritture. Sulle rotte dell'ente lo fa il middleware `tenancy::resolve_tenant`
  (transazione di Laravel per tutta la richiesta, annullata se la risposta è un errore) e
  l'estrattore `CurrentAccount` (`tenancy::act_as`). Job, task e comandi usano `tenancy::run(ente, …)`.
  Mai filtrare su `tenant_id` a mano al posto di questo, mai usare la connessione `owner` per i dati.
- **Contratto OpenAPI identico**. Dopo ogni modifica: `ops/cargo.sh run -q -- openapi` deve
  coincidere byte per byte con `web/src/lib/api/openapi.json` (anche i commenti `///` sui tipi del
  contratto finiscono lì). Se il contratto cambia apposta, rigenerare i tipi del web (`npm run gen:api`).
- **Errori nel formato dell'API**: `{"error": {"code", "detail"}}`, tradotti dal web. `AppError` resta
  il tipo degli errori di dominio; `error::laravel_response` porta lì validazione (400, il messaggio
  della regola è il codice, più `fields` col codice di ogni campo, che il web mostra sotto il campo
  con `lib/field-errors.ts`), policy (il messaggio del rifiuto è il codice) e 404 dei modelli.
- **Corpo solo JSON**: gli handler prendono `crate::http::Valid<T>` (415 se il `Content-Type` non è
  JSON), mai il `Valid` di Laravel, che accetta anche i moduli HTML inviabili da un'altra pagina
  dello stesso sito; chi legge `request.json()` chiama prima `crate::http::require_json`.
  `SpoofMethods` è tolto (`_method`). Eccezioni: le rotte OAuth della RFC e il fornitore SSO finto.
  Allo stesso modo le query passano da `crate::http::Query<T>`, mai dal `Query` di Laravel, che nei
  campi facoltativi scarta i valori non validi e allarga la risposta senza dirlo.
- **Limiti per IP** (`guard.rs`): il percorso si confronta senza barre finali, che il router di
  Laravel ignora.
- **IP del client**: `tenancy::client_ip` è `request.ip()` di Laravel, per limiti, audit e sessioni;
  i proxy fidati sono gli indirizzi di `TRUST_PROXY` (`app.rs`), mai `*`.
- **Date**: i modelli usano `laravel::time` (jiff), il contratto chrono; si converte con `support::time`.
  Il giorno italiano non è mai `col::date`, `current_date` né `col at time zone 'Europe/Rome'` su un `timestamp`:
  è `tenancy::today()` o `(now() at time zone 'Europe/Rome')::date`, per una colonna `((col at time zone 'UTC') at time zone 'Europe/Rome')`.
  I default degli istanti sono `(now() at time zone 'utc')`.

## Comandi

Rust 1.99 è solo nel container: `ops/cargo.sh <comando cargo>`.

- Test: `ENV_FILE=.env.testing ops/cargo.sh test` (database `gestionale_test`)
- Migrazioni: `ops/cargo.sh run -- migrate --force --database owner`
- Dati di sviluppo: `ops/cargo.sh run -- db:seed dev --database owner`, `ops/cargo.sh run -- db:seed examples`
- Schema delle migrazioni da confrontare: `ops/schema-dump.sh` (database `gestionale_schema`)
- Lint e formato: `ops/cargo.sh clippy --all-targets -- -D warnings`, `ops/cargo.sh fmt`
- Sviluppo (API 3110 e pagine 5180): `ops/dev.sh`
- Web: `npm --prefix web run check`, `npm --prefix web run gen:api`

## Dati

Il database di sviluppo `gestionale` contiene dati reali dell'ente `bandadisona` (anche minori): mai
usarlo per test o schermate. Prove nel browser solo sugli enti `esempio-*`.

## Convenzioni

- Leggere sempre la documentazione della versione installata prima di usare un'API del framework
  (skill `writing-laravel-rust-apps`), non andare a memoria né copiare da Laravel PHP.
- Commenti e messaggi di commit in italiano; commit convenzionali.
- Nomi dei file in inglese, anche per documenti e test. Le migrazioni già esistenti non si rinominano
  (il nome è registrato nel database) e le cartelle delle rotte web restano in italiano: sono gli URL.

## Skill

In `.agents/skills/`: `writing-laravel-rust-apps`, `database-and-models`, `validation-and-input`,
`auth-and-authorization`, `queues-and-workflows`, `testing-laravel-rust-apps`. `inertia-frontend`
non serve: il frontend è SvelteKit.

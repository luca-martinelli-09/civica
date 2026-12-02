# Migrazione del backend su Laravel Rust

Diario del passaggio dal backend axum (`gestionale-asd/backend`, che resta intatto) a
[Laravel Rust](https://laravel.com/rust/docs) 0.1.4 (crate `laravel-rust`, in beta). Il frontend
SvelteKit (`web/`) è lo stesso: parla con l'API JSON sotto `/api`, niente Inertia.

## Come è fatto

| Pezzo | Prima (axum) | Ora (Laravel Rust) |
|---|---|---|
| Avvio | `main.rs` con i sottocomandi a mano | `app::configure().run()` (`src/app.rs`): `serve` senza argomenti, gli altri come comandi Laravel |
| Rotte | `OpenApiRouter` di utoipa-axum, annidato in `/api` | file di rotte API di Laravel (`src/routes.rs`, prefisso `/api`), `route:list` |
| Contratto OpenAPI | utoipa, `cargo run -- openapi` | uguale: lo stesso `routes!(…)` registra l'handler in Laravel e nel contratto. Il file generato è identico byte per byte a `web/src/lib/api/openapi.json` |
| Handler | handler axum | gli stessi handler axum, montati nel router di Laravel con l'adattatore `routes::Axum` (Laravel accetta qualsiasi estrattore axum) |
| Stato | `State<AppState>` di axum | `crate::State<AppState>`: lo stesso estrattore, che prende lo stato dal container di Laravel (`with_services` → singleton; nei test `app.swap(state)`) |
| Ente e RLS | middleware `resolve_tenant` + `tenancy::begin` | uguale: `resolve_tenant` è un layer sul gruppo delle rotte dell'ente; ogni query passa da `tenancy::begin*`, che apre la transazione con `app.tenant_id`, `app.reach`… |
| Database | sqlx 0.8, pool `app_user` | uguale (`RLS_DATABASE_URL`). Laravel ha la sua connessione (`DATABASE_URL`, `app_owner`) solo per le migrazioni e i comandi |
| Migrazioni | `sqlx::migrate!("../db/migrations")` | migrazioni di Laravel in `database/migrations`: ogni `.rs` esegue il suo `.sql` così com'è (`unprepared`) |
| Worker | `tokio::spawn` di tre cicli | tick di Laravel nel processo che serve l'API: `lavori` (2 s), `prenotazioni-trattenute` (1 min), `posti-offerti` (5 min), `scadenze-e-avvisi` (1 h), `incassi-online` (2 min) |
| Email | `lettre` diretto | `laravel::mail` con un trasporto SMTP nostro (`src/smtp.rs`, su lettre), `MAIL_MAILER=smtp`; `log` nei test |
| Test | `#[tokio::test]` + `app(state).oneshot` | `#[laravel::test]` con l'`Application` del test; le richieste passano da `Application::into_router()` (kernel, middleware e rotte veri) |
| Rust | stabile | 1.99 (richiesto da Laravel Rust), nel container `gestionale-rust-tools`: `ops/cargo.sh …` |

### Cosa non dà il framework (e come è coperto)

1. **RLS con FORCE**: nessun aggancio nel framework. Resta il nostro codice (`tenancy.rs`): il
   layer `resolve_tenant` sul gruppo delle rotte dell'ente e `tenancy::begin*` per ogni
   transazione. Il database di Laravel non si usa per i dati: la sua transazione dei test
   (`refresh_database`) non sarebbe vista dal pool `app_user`, quindi i test si isolano come
   prima, con enti nuovi a ogni test, in un database a parte (`gestionale_test`).
2. **OpenAPI**: utoipa, con la macro `routes!` nostra (`src/routes.rs`) che usa quella di
   utoipa-axum e in più registra l'handler in Laravel col percorso e i metodi di `#[utoipa::path]`.
3. **MCP e OAuth**: portati così come sono; i tool MCP chiamano le rotte dell'ente dentro il
   processo con un router axum uguale (`routes::tenant_router`).
4. **SMTP**: `src/smtp.rs` implementa `laravel::mail::Transport` su lettre.
5. **Webhook con HMAC e corpo grezzo**: invariati (handler axum con `Bytes`).
6. **Modelli MiniJinja dal database con versioni**: invariati (`templates.rs`, `layouts.rs`,
   `document_templates.rs`, `emails.rs`); le viste di Laravel non servono.
7. **Cifratura con `MASTER_KEY`, passkey, 2FA, SSO**: il framework non li copre; portati invariati.

### Differenze di comportamento da sapere

- **serde_json**: Laravel accende `arbitrary_precision` e `preserve_order`. Con la prima un numero
  passato a MiniJinja o a un altro serializzatore (YAML) diventava una mappa: `templates::jinja`
  e `config_api::yaml` convertono i valori. Con la seconda gli oggetti JSON tengono l'ordine
  d'inserimento invece di quello alfabetico (nelle risposte cambia solo l'ordine delle chiavi);
  dove l'ordine conta (query dei tool MCP, YAML, dati dei modelli) si ordina a mano.
- **Middleware di Laravel tolti** perché cambiavano l'API: `SecurityHeaders` (le nostre
  intestazioni sono in `guard.rs`), `TrustHosts` (i domini propri degli enti), `TrimStrings` e
  `ConvertEmptyStringsToNull` (il JSON arriva com'è), `HandleCors` (prima non c'era).
  `Timeout::none()` come prima; `X-Forwarded-For` passa sempre (l'IP lo sceglie `client_ip` con
  `TRUST_PROXY`, come prima).
- **Percorsi**: dentro gli handler il percorso ora ha `/api` davanti; i due controlli che lo
  leggono (2FA obbligatoria, ente in sola lettura) lo tolgono.
- **Salute**: `GET /health` è la rotta di salute di Laravel.
- **Porte e database di sviluppo**: Postgres su 5434 (database `gestionale` e `gestionale_test`),
  API su 3110, pagine su 5180, PDF su 3201, così il progetto vecchio può restare acceso.

## Stato (2/12/2026)

Tutto il codice del backend è portato: 450 rotte documentate più OAuth, MCP, SSO di sviluppo,
documentazione e contratto; i comandi (`migrate`, `seed-dev`, `seed-examples`, `openapi`,
`operator-add`, `tenant-backup`, `tenant-restore`, `backup-all`); il worker (job, email, webhook,
esportazioni, promemoria, solleciti, credito scaduto, recuperi, sessioni di pagamento, cestino,
incassi online) come tick.

| Verifica | Esito |
|---|---|
| Test unitari | 97 verdi |
| Test d'integrazione (`#[laravel::test]`, tutte le aree: accesso e tenancy, persone, soci, offerte, economia, prenotazioni, registro, organi e staff, inventario, comunicazioni, MCP, webhook, esportazioni…) | 181 verdi, 1 ignorato come prima (`confronto_civicrm`, vuole un'estrazione) |
| `clippy --all-targets -D warnings`, `fmt` | puliti |
| Contratto OpenAPI | identico a `web/src/lib/api/openapi.json` |
| Browser su `esempio-sport` (API Laravel + web invariato) | accesso col fornitore di sviluppo, home, persone, libro soci; nessun errore 5xx; IP del client nelle sessioni |

Da fare:
- prova nel browser delle altre aree e degli altri enti d'esempio (`esempio-banda`, `-aps`,
  `-oratorio`), e `npm run demo` per riempirli;
- `npm run build/lint/check/check:i18n` del web nella cartella nuova (il codice è lo stesso;
  cambiano solo le porte predefinite e il percorso di `error.rs` in `check-i18n.js`);
- la CI (`.github/workflows/ci.yml`) è aggiornata ma mai eseguita;
- i test SQL (`db/test.sh`) non sono stati rilanciati: le migrazioni sono le stesse.

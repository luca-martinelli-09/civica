# Gestionale ASD / APS

SaaS multi-ente per associazioni sportive, polisportive e APS. Documenti: [analisi funzionale](docs/functional-analysis.md), [schema dati](docs/data-schema.md), [piano di sviluppo](docs/development-plan.md), [esempi di configurazione](docs/configuration-examples.md).

| Cartella | Contenuto |
|---|---|
| `src/`, `tests/` | API Rust su [Laravel Rust](https://laravel.com/rust/docs) (handler axum, sqlx con la RLS); vedi [migrazione](docs/laravel-migration.md) |
| `database/migrations/` | Migrazioni di Laravel, ognuna col suo SQL (PostgreSQL 18) |
| `db/` | Ruoli di sviluppo e test SQL di isolamento |
| `web/` | SvelteKit + shadcn-svelte + Paraglide |

## Avvio in locale

Requisiti: Docker (Rust 1.99 sta nell'immagine `gestionale-rust-tools`: `ops/cargo.sh` lancia cargo
lì dentro, in rete con l'host), Node 24.

```bash
cp .env.example .env   # poi cambiare DEV_SEED_PASSWORD; .env.testing uguale ma con gestionale_test, MAIL_MAILER=log e TRUST_PROXY=127.0.0.1
docker compose up -d --wait
ops/cargo.sh run -- key:generate
ops/cargo.sh run -- migrate --force --database owner && ops/cargo.sh run -- db:seed dev --database owner
(cd web && npm install)
```

Poi, dalla radice, API e pagine insieme (Ctrl-C le ferma tutte e due):

```bash
npm run dev
```

Per i quattro enti d'esempio (polisportiva, banda, APS, oratorio): `ops/cargo.sh run -- db:seed examples`,
poi con l'API accesa `npm run demo`. Si entra con `DEV_SEED_EMAIL` / `DEV_SEED_PASSWORD` su
<http://esempio-sport.localhost:5180>, `esempio-banda`, `esempio-aps` ed `esempio-oratorio`.

Le porte stanno in `.env`: `SERVER_PORT`/`BIND` per l'API (3110), `WEB_PORT` per le pagine (5180);
Postgres su 5434 e PDF su 3201, così il progetto vecchio può restare acceso accanto.

Documentazione dell'API, generata dal contratto: <http://ente-a.localhost:5180/api/docs> (contratto
in `/api/openapi.json`). Le rotte registrate: `ops/cargo.sh run -- route:list`.

In sviluppo le email arrivano in Mailpit (<http://localhost:8025>).

## Test

```bash
ops/schema-dump.sh > /tmp/schema.sql                # schema delle migrazioni (gestionale_schema), per confrontarlo
ENV_FILE=.env.testing ops/cargo.sh test             # unitari e d'integrazione (#[laravel::test]) su gestionale_test
(cd web && npm run build && npm run lint && npm run check && npm run check:i18n)
```

## Convenzioni da ricordare

- L'API si connette come `app_user` (`RLS_DATABASE_URL`), soggetto alla Row Level Security: ogni query passa da `tenancy::begin`, che imposta l'ente nella transazione. Laravel e le migrazioni usano `app_owner` (`DATABASE_URL`).
- Ogni nuovo endpoint protetto va aggiunto a `PROTECTED` in `tests/it/api_isolation.rs`.
- Le scritture di un utente passano da `account.begin(&pool)`: l'audit automatico (trigger della migrazione 0011) registra l'account come autore, con prima e dopo delle sole colonne cambiate. Gli eventi di dominio (`events::emit`, es. `person.created`) si scrivono nella stessa transazione.
- Ogni handler ha la sua annotazione `#[utoipa::path]` ed entra con `routes!(…)` in `src/routes.rs`: la stessa riga lo registra nel router di Laravel e nel contratto. Dopo una modifica all'API: `ops/cargo.sh run -q -- openapi > web/src/lib/api/openapi.json`, poi `npm run gen:api` in `web/`. I tipi del frontend vengono da `Schemas` in `#lib/api.js`, mai scritti a mano.
- `npm run check:i18n` verifica che l'italiano abbia ogni chiave usata nel codice, ogni chiave delle altre lingue e il testo di ogni codice di errore del backend.
- L'API restituisce solo codici di errore (`auth.invalid_credentials`); i testi stanno in `web/messages/*.json` con chiave `error_<codice con _>`.
- SvelteKit 3 usa gli import `#lib/...` di `package.json`: servono percorsi completi (`#lib/api.js`, `#lib/components/ui/button/index.js`).
- I componenti in `web/src/lib/components/ui` sono generati da shadcn-svelte: si aggiornano con la CLI, non a mano.

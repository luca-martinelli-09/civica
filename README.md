<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/logo-dark.svg">
    <img src="docs/images/logo-light.svg" alt="Civica" height="72">
  </picture>
</h1>

**Soci, iscrizioni, pagamenti e prenotazioni della tua associazione, in un posto solo.**

Civica è la piattaforma web per gestire un'associazione: soci, iscrizioni, pagamenti, attività, prenotazioni e
adempimenti. È pensata per ASD e polisportive, APS e Pro Loco, bande e scuole di musica, oratori.
Una sola installazione ospita più enti, ognuno con il suo indirizzo, i suoi dati e le sue regole.

Non è un programma su misura per un tipo di associazione: è fatto di blocchi generici (persone,
offerte, regole di prezzo, registro, spazi, inventario, organi) che ogni ente configura senza
scrivere codice, partendo da un profilo pronto.

> 🚧 Progetto in sviluppo.

![Home del gestionale: cose da fare, incassi, soci attivi e scadenze](docs/images/home.webp)

## 📸 Uno sguardo

| Iscritti, con quanto resta da pagare | Inventario, con strumenti e divise in consegna |
|---|---|
| ![Elenco degli iscritti di una polisportiva](docs/images/enrollments.webp) | ![Inventario degli strumenti di una banda](docs/images/inventory.webp) |

<table>
  <tr>
    <th>Portale di soci e famiglie</th>
    <th>Lo stesso, dal telefono</th>
  </tr>
  <tr>
    <td width="74%"><img src="docs/images/portal.webp" alt="Attività disponibili nel portale, dal computer"></td>
    <td><img src="docs/images/portal-phone.webp" alt="Attività disponibili nel portale, dal telefono"></td>
  </tr>
</table>

Enti, persone e importi delle immagini sono inventati.

## 👥 Chi lo usa

| Chi | Dove | Per fare cosa |
|---|---|---|
| Segreteria, tesoriere, responsabili di sezione | Gestionale | Anagrafiche, iscrizioni, incassi, ricevute, scadenze, libro soci |
| Allenatori, maestri, animatori | Gestionale, dal telefono | Registro di lezioni e allenamenti, presenze |
| Soci e famiglie | Portale (`/portale`) | Iscrivere sé e i figli, pagare, scaricare ricevute, caricare documenti, prenotare |
| Chi non è socio | Pagine pubbliche e widget | Vedere le attività, registrarsi, prenotare uno spazio |
| Chi gestisce la piattaforma | Console (`/console`) | Creare e archiviare enti, operatori, registro delle azioni |

## ✨ Cosa fa

- 🧑‍🤝‍🧑 **Persone e soci**: famiglie e tutori, organizzazioni, campi personalizzati, unione dei doppioni,
  import guidato da Excel o CSV, stati del socio calcolati da regole, libro soci, tessere con QR.
- 🏐 **Attività**: corsi, squadre, grest ed eventi, con requisiti, posti, opzioni, gruppi e registro
  delle presenze.
- 💶 **Pagamenti**: listini, sconti a regola, rate e solleciti; incassi allo sportello, bonifici,
  Stripe e PayPal con le chiavi di ogni entità; ricevute numerate e riepilogo per il 730.
- 📒 **Contabilità**: cassa, estratto conto, prima nota, rendiconti, dati per il commercialista.
  Le fatture elettroniche si scaricano in XML: l'invio allo SdI si fa a mano.
- 📅 **Prenotazioni**: spazi ed eventi, tariffari, controllo degli ingressi con QR.
- 🗳️ **Vita associativa**: organi e cariche, collaboratori e volontari, contributi e sponsor, progetti,
  inventario e prestiti.
- 🛡️ **Adempimenti**: consensi e informative, documenti a scadenza, tutela dei minori, infortuni, dati
  per il RASD.
- ✉️ **Comunicazioni e documenti**: avvisi, promemoria, modelli di email e PDF con l'identità dell'ente.
- 🔌 **Integrazioni**: API con chiavi, webhook, widget per siti esterni, esportazioni e un server MCP
  per collegare un assistente, con permessi separati per area.

L'interfaccia è in italiano, inglese e tedesco. Il perimetro completo, comprese le parti ancora da
fare, è nell'[analisi funzionale](docs/functional-analysis.md).

## 🧱 Com'è fatto

| Parte | Tecnologia |
|---|---|
| API | Rust 1.100, [Laravel Rust](https://laravel.com/rust/docs) (in beta), contratto OpenAPI generato dal codice |
| Pagine | SvelteKit 3, Svelte 5, shadcn-svelte, Tailwind CSS 4, Paraglide per le lingue |
| Dati | PostgreSQL 18, con la Row Level Security che separa gli enti |
| PDF | Gotenberg |

La separazione fra enti sta nel database, non solo nel codice: l'API si connette con un ruolo
soggetto alla Row Level Security e ogni richiesta gira in una transazione legata a un solo ente.

| Cartella | Contenuto |
|---|---|
| `src/` | API: rotte, handler, logica, modelli, lavori periodici |
| `web/` | Gestionale, portale, console, pagine pubbliche e widget |
| `database/` | Migrazioni e dati di sviluppo |
| `profiles/` | Profili pronti: `sport`, `banda`, `aps`, `oratorio` |
| `tests/it/` | Test d'integrazione |
| `ops/` | Script di sviluppo ed esempio di produzione |
| `docs/` | Documentazione |

## 🚀 Avvio in locale

Servono Docker e Node 26. Rust non va installato: `ops/cargo.sh` lancia cargo in un container.

**1. L'immagine con Rust**, una volta sola:

```bash
docker build -t gestionale-rust-tools - <<'DOCKERFILE'
FROM rust:1.100-slim-trixie
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config libssl-dev \
 && rm -rf /var/lib/apt/lists/* && rustup component add rustfmt clippy
DOCKERFILE
```

**2. Configurazione e servizi.** In `.env` cambiare `DEV_SEED_PASSWORD`. `compose.yaml` avvia
database e PDF; Mailpit, che raccoglie le email di prova, si avvia a parte:

```bash
cp .env.example .env
docker compose up -d --wait
docker run -d --name mailpit -p 127.0.0.1:1025:1025 -p 127.0.0.1:8025:8025 axllent/mailpit
```

**3. Database, dati di sviluppo e dipendenze delle pagine:**

```bash
ops/cargo.sh run -- key:generate
ops/cargo.sh run -- migrate --force --database owner
ops/cargo.sh run -- db:seed dev --database owner
npm --prefix web install
```

**4. Avvio** di API, code, lavori periodici e pagine insieme (Ctrl-C ferma tutto):

```bash
ops/dev.sh
```

Si entra su <http://ente-a.localhost:5180> con `DEV_SEED_EMAIL` e `DEV_SEED_PASSWORD` di `.env`.

| Indirizzo | Cosa |
|---|---|
| <http://ente-a.localhost:5180> | Le pagine di un ente di sviluppo (c'è anche `ente-b`) |
| <http://ente-a.localhost:5180/api/docs> | Documentazione dell'API |
| <http://localhost:8025> | Email inviate in sviluppo |

Le porte di API (3110) e pagine (5180) si cambiano in `.env`; il database è sulla 5434, i PDF sulla
3201.

### 🎭 Enti d'esempio

Quattro enti inventati, uno per profilo. Il secondo comando li riempie di dati e vuole l'API accesa:

```bash
ops/cargo.sh run -- db:seed examples
npm run demo
```

Si aprono con le stesse credenziali su <http://esempio-sport.localhost:5180>,
<http://esempio-banda.localhost:5180>, <http://esempio-aps.localhost:5180> e
<http://esempio-oratorio.localhost:5180>.

## ✅ Test e controlli

I test usano il database `gestionale_test`, creato insieme a quello di sviluppo. Serve un
`.env.testing`: una copia di `.env` con questi valori cambiati.

```ini
APP_ENV=testing
RUST_MIN_STACK=8388608
OWNER_DATABASE_URL=postgres://app_owner:app_owner@127.0.0.1:5434/gestionale_test
DATABASE_URL=postgres://app_user:app_user@127.0.0.1:5434/gestionale_test
MAIL_MAILER=log
TRUST_PROXY=127.0.0.1
```

```bash
ENV_FILE=.env.testing ops/cargo.sh test
ops/cargo.sh fmt --check
ops/cargo.sh clippy --all-targets -- -D warnings
(cd web && npm run build && npm run lint && npm run check && npm run check:i18n)
```

Se cambia l'API, si rigenerano il contratto e i tipi delle pagine:

```bash
ops/cargo.sh run -q -- openapi > web/src/lib/api/openapi.json
npm --prefix web run gen:api
```

## 🐳 Produzione con Docker

Il [`Dockerfile`](Dockerfile) costruisce due immagini, una per l'API e una per le pagine; GitHub
Actions le pubblica su GitHub Container Registry a ogni release (tag `v1.2.3`). In
[`ops/production/`](ops/production) c'è un `compose.yaml` completo, con HTTPS automatico e una
variante per Cloudflare Tunnel. Installazione, aggiornamenti e backup sono nella
[guida alla produzione](docs/production.md).

## 📚 Documentazione

- [Analisi funzionale](docs/functional-analysis.md): che cosa deve fare il prodotto e perché
- [Schema dei dati](docs/data-schema.md)
- [Esempi di configurazione](docs/configuration-examples.md) dei profili
- [Piano di sviluppo](docs/development-plan.md)
- [Convenzioni dell'interfaccia](docs/interface-conventions.md), [portale](docs/portal-structure.md) e [console](docs/console-structure.md)
- [Accessi per area](docs/mcp-areas.md) di chiavi API e server MCP
- [Passaggio a Laravel Rust](docs/laravel-migration.md)

Chi modifica il codice parta da [`AGENTS.md`](AGENTS.md), con la struttura dell'API e le regole da
rispettare. Per le pagine, in più:

- i testi stanno in `web/messages/*.json`; l'API restituisce solo codici di errore, tradotti con la
  chiave `error_<codice con _ al posto dei punti>`;
- gli import `#lib/…` vogliono il percorso completo (`#lib/api.js`);
- i componenti in `web/src/lib/components/ui` si aggiornano con la CLI di shadcn-svelte, non a mano.

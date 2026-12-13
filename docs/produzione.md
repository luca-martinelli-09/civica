# Produzione con Docker

Due immagini, costruite dallo stesso [`Dockerfile`](../Dockerfile) e pubblicate su GitHub Container
Registry dal workflow [`immagini.yml`](../.github/workflows/immagini.yml):

| Immagine | Contenuto | Comando predefinito |
|---|---|---|
| `ghcr.io/<proprietario>/<repository>-api` | il binario Rust in release (migrazioni, modelli, testi e profili sono dentro) | l'API sulla porta 3110 |
| `ghcr.io/<proprietario>/<repository>-web` | le pagine SvelteKit (adapter-node) | `node build` sulla porta 3000 |

L'immagine `-api` fa anche da worker (`queue:work`), scheduler (`schedule:work`), migrazioni
(`migrate --force --database owner`) e comandi (`operator-add`, `tenant-backup`…): cambia solo
l'argomento.

## Quando si pubblicano

- push su `main` → tag `latest`, `main` e `sha-<commit>`;
- tag git `v1.2.3` → `1.2.3`, `1.2` e `sha-<commit>`;
- a mano da GitHub (Actions → Immagini Docker → Run workflow);
- nelle pull request che toccano Dockerfile o workflow le immagini si costruiscono soltanto.

Il workflow usa il `GITHUB_TOKEN` del repository, nessun segreto da configurare. Al primo push i
pacchetti su GHCR nascono **privati**: sul server serve `docker login ghcr.io` con un token
personale con il permesso `read:packages`, oppure si rendono pubblici dalle impostazioni del
pacchetto.

## Il server

In [`ops/produzione/`](../ops/produzione/) c'è tutto quello che va sul server:

| File | A cosa serve |
|---|---|
| `compose.yaml` | database, PDF (Gotenberg), migrazioni, API, worker, scheduler, pagine, Caddy |
| `env.esempio` | le variabili, commentate: si copia in `.env` |
| `Caddyfile` | HTTPS automatico; `/api/*` all'API, il resto alle pagine |
| `db-init/00-ruoli.sh` | al primo avvio del database crea `app_owner` e `app_user` con le password di `.env` |

Prima installazione:

```bash
# sul server, nella cartella con i file di ops/produzione/
cp env.esempio .env && chmod 600 .env       # compilare: dominio, password, chiavi, SMTP
docker run --rm ghcr.io/<proprietario>/<repository>-api key:generate --show   # → APP_KEY
openssl rand -base64 32                     # → MASTER_KEY (copiarla anche fuori dal server)
docker compose pull
docker compose up -d
docker compose logs -f migrate api          # migrazioni, poi l'API
# il primo operatore della console (https://BASE_DOMAIN/console)
OPERATOR_PASSWORD='…almeno 12 caratteri…' docker compose run --rm --no-deps -e OPERATOR_PASSWORD api operator-add nome@example.it "Nome Cognome"
```

Se il primo avvio del database si ferma (nei log di `db`: `00-ruoli.sh: Permission denied` o un
errore di `psql`), la cartella dei dati resta inizializzata senza i ruoli e `db-init` non ripartirà
più: correggere la causa (lo script deve essere leggibile da tutti, `chmod 755 db-init/00-ruoli.sh`),
poi `docker compose down` e `docker volume rm <progetto>_db-data` (è vuoto) e ripartire.

Aggiornamento: `docker compose pull && docker compose up -d`. Il servizio `migrate` parte prima di
API, worker e scheduler e applica le migrazioni nuove; se fallisce, gli altri non ripartono con il
codice nuovo. Per fissare una versione, `VERSIONE=1.2.3` in `.env`.

### DNS e certificati

- record A/AAAA di `BASE_DOMAIN` e di `*.BASE_DOMAIN` verso il server;
- `DOMAIN_CNAME_TARGET` è il nome che gli enti usano nel CNAME dei loro domini propri (record A
  anche per lui).

Caddy prende il certificato del dominio principale all'avvio e quelli di ogni sottodominio o
dominio proprio al primo accesso, solo se l'API li riconosce (`/api/tls-ask`): nessuno può far
emettere certificati per nomi a caso.

### Rete e IP dei client

I container stanno nella rete `interna` (`RETE_INTERNA`, predefinita `172.30.0.0/24`); `TRUST_PROXY`
dell'API è quella rete, così solo Caddy può dichiarare l'IP del client per limiti e registro. Il
database e il servizio PDF non espongono porte sull'host.

### Dati e backup

| Volume | Contenuto |
|---|---|
| `db-data` | PostgreSQL 18 |
| `storage` | file degli enti (`app/`) e backup notturni di ogni ente (`backup/`, `BACKUP_KEEP_DAYS` giorni) |
| `caddy-data` | certificati |

Lo scheduler scrive i backup per ente ogni notte, ma restano sul server: vanno copiati fuori sede
(es. `restic` o `rclone` sul volume `storage`), insieme a un `pg_dump` completo del database.
Senza `MASTER_KEY` i dati cifrati e i backup non si leggono: va conservata fuori dal server.

## Prima dei dati reali

Restano dal piano (F14): approvazione di DPA, termini e DPIA, test di intrusione sull'ambiente di
produzione, monitoraggio con avvisi.

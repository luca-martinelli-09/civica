# Produzione con Docker

Due immagini, costruite dallo stesso [`Dockerfile`](../Dockerfile) e pubblicate su GitHub Container
Registry dal workflow [`images.yml`](../.github/workflows/images.yml):

| Immagine | Contenuto | Comando predefinito |
|---|---|---|
| `ghcr.io/<proprietario>/<repository>-api` | il binario Rust in release (migrazioni, modelli, testi e profili sono dentro) | l'API sulla porta 3110 |
| `ghcr.io/<proprietario>/<repository>-web` | le pagine SvelteKit (adapter-node) | `node build` sulla porta 3000 |

L'immagine `-api` fa anche da worker (`queue:work`), scheduler (`schedule:work`), migrazioni
(`migrate --force --database owner`) e comandi (`operator-add`, `tenant-backup`…): cambia solo
l'argomento.

## Quando si pubblicano

- release su GitHub, cioè il suo tag git `v1.2.3` → `1.2.3`, `1.2`, `latest` e `sha-<commit>` (una
  versione di prova, es. `v1.2.3-rc.1`, non sposta `latest`); un push su `main` non pubblica nulla;
- a mano da GitHub (Actions → Immagini Docker → Run workflow);
- nelle pull request che toccano Dockerfile o workflow le immagini si costruiscono soltanto.

Il workflow usa il `GITHUB_TOKEN` del repository, nessun segreto da configurare. Al primo push i
pacchetti su GHCR nascono **privati**: sul server serve `docker login ghcr.io` con un token
personale con il permesso `read:packages`, oppure si rendono pubblici dalle impostazioni del
pacchetto.

## Il server

In [`ops/production/`](../ops/production/) c'è tutto quello che va sul server:

| File | A cosa serve |
|---|---|
| `compose.yaml` | database, PDF (Gotenberg), migrazioni, API, worker, scheduler, pagine, Caddy |
| `env.example` | le variabili, commentate: si copia in `.env` |
| `Caddyfile` | HTTPS automatico; `/api/*` all'API, il resto alle pagine |
| `compose.cloudflare.yaml`, `Caddyfile.cloudflare` | variante dietro Cloudflare Tunnel (sotto) |
| `db-init/00-roles.sh` | al primo avvio del database crea `app_owner` e `app_user` con le password di `.env` |

Prima installazione:

```bash
# sul server, nella cartella con i file di ops/production/
cp env.example .env && chmod 600 .env       # compilare: dominio, password, chiavi, SMTP
docker run --rm ghcr.io/<proprietario>/<repository>-api key:generate --show   # → APP_KEY
openssl rand -base64 32                     # → MASTER_KEY (copiarla anche fuori dal server)
docker compose pull
docker compose up -d
docker compose logs -f migrate api          # migrazioni, poi l'API
# il primo operatore della console (https://BASE_DOMAIN/console)
OPERATOR_PASSWORD='…almeno 12 caratteri…' docker compose run --rm --no-deps -e OPERATOR_PASSWORD api operator-add nome@example.it "Nome Cognome"
```

Se il primo avvio del database si ferma (nei log di `db`: `00-roles.sh: Permission denied` o un
errore di `psql`), la cartella dei dati resta inizializzata senza i ruoli e `db-init` non ripartirà
più: correggere la causa (lo script deve essere leggibile da tutti, `chmod 755 db-init/00-roles.sh`),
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

### Con Cloudflare Zero Trust (tunnel)

Variante senza porte aperte sul server: `cloudflared` apre un tunnel in uscita verso Cloudflare,
che fa l'HTTPS e porta le richieste a Caddy in HTTP. Caddy non pubblica porte e non chiede
certificati (`Caddyfile.cloudflare`).

1. Il dominio deve essere su Cloudflare (DNS gestito lì).
2. Zero Trust → Networks → Tunnels → crea un tunnel di tipo `cloudflared` e copia il token in
   `CLOUDFLARE_TUNNEL_TOKEN` nel `.env`.
3. Nel tunnel, due *public hostname* verso il servizio HTTP `caddy:80`: `BASE_DOMAIN` e
   `*.BASE_DOMAIN`. Cloudflare crea i record DNS proxied; il certificato Universal copre un solo
   livello di sottodominio, cioè proprio `<ente>.BASE_DOMAIN`.
4. Avvio: `docker compose -f compose.yaml -f compose.cloudflare.yaml up -d`, oppure
   `COMPOSE_FILE=compose.yaml:compose.cloudflare.yaml` nel `.env` e i soliti `docker compose …`.
   `ACME_EMAIL` resta obbligatoria per il compose, ma qui non si usa.

IP dei client: Caddy si fida solo di `cloudflared` (rete interna), prende l'IP reale da
`Cf-Connecting-Ip` e lo passa all'API come unico valore di `X-Forwarded-For`, con
`X-Forwarded-Proto: https` di Cloudflare (cookie `Secure` e indirizzi delle pagine ne dipendono).

Limiti e accortezze:

- i **domini propri degli enti** (CNAME verso `DOMAIN_CNAME_TARGET`) col solo tunnel non
  funzionano: servono Cloudflare for SaaS (custom hostname, con `DOMAIN_CNAME_TARGET` sul
  *fallback origin*) oppure la variante normale con Caddy e on-demand TLS;
- **Cloudflare Access** è facoltativo: per proteggere la console, un'applicazione *self-hosted*
  su `BASE_DOMAIN/console` (e `BASE_DOMAIN/api/platform`). Mai davanti al resto: portale delle
  famiglie, prenotazioni pubbliche e widget sono pubblici, e devono restare raggiungibili senza
  Access i webhook (`/api/webhooks/*`), il ritorno dai pagamenti (`/api/stripe/return`, `/api/paypal/return`) e il ritorno dell'SSO (`/api/sso/callback`).

### Verifica in due passaggi della console

Gli operatori della console entrano con password e codice dell'app (TOTP); la verifica è
obbligatoria e si attiva al primo accesso. `OPERATOR_2FA=false` la spegne: si entra con la sola
password, mentre segreti e codici di recupero già attivati restano salvati e tornano a valere
riaccendendola.

**Da non fare in produzione**: la console apre ogni ente. Con `APP_ENV=production` il server
rifiuta di partire con `OPERATOR_2FA=false`, a meno di
`OPERATOR_2FA_ALLOW_DISABLED_IN_PRODUCTION=true` (per un'emergenza, per esempio un telefono perso
da tutti gli operatori; meglio `operator-add --reset-2fa`). Finché è spenta il server lo scrive nei
log all'avvio, la console mostra il banner «Verifica in due passaggi disattivata» e il registro
delle azioni annota ogni accesso fatto senza (`session.login_without_2fa`).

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

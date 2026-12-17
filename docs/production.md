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

Ogni immagine vale per server Intel/AMD (`linux/amd64`) e ARM (`linux/arm64`): Docker scarica da solo
quella giusta.

Il workflow usa il `GITHUB_TOKEN` del repository, nessun segreto da configurare. Al primo push i
pacchetti su GHCR nascono **privati**: sul server serve `docker login ghcr.io` con un token
personale con il permesso `read:packages`, oppure si rendono pubblici dalle impostazioni del
pacchetto.

## Il server

In [`ops/production/`](../ops/production/) c'è tutto quello che va sul server:

| File | A cosa serve |
|---|---|
| `compose.yaml` | database, PDF (Gotenberg), migrazioni, API, worker, scheduler, pagine, Caddy (servizio `civica`); rete Docker `civica` |
| `Caddyfile` | HTTPS automatico; `/api/*` all'API, il resto alle pagine |
| `compose.cloudflare.yaml`, `Caddyfile.cloudflare` | variante dietro Cloudflare Tunnel (sotto) |
| `db-init/00-roles.sh` | al primo avvio del database crea i due utenti dell'applicazione |

### Prima installazione

Sul server, nella cartella con i file di `ops/production/`, si scrive un `.env` con cinque variabili.
Questo comando genera password e chiavi; dominio e SMTP vanno corretti a mano:

```bash
(umask 077 && cat > .env <<EOF
BASE_DOMAIN=example.it
SMTP_URL=smtps://utente:password@smtp.example.it:465
DB_PASSWORD=$(openssl rand -hex 24)
APP_KEY=base64:$(openssl rand -base64 32)
MASTER_KEY=$(openssl rand -base64 32)
EOF
)
```

| Variabile | Cosa |
|---|---|
| `BASE_DOMAIN` | dominio principale: console e attivazione; ogni ente sta su `<ente>.BASE_DOMAIN` |
| `SMTP_URL` | `smtps://utente:password@host:465`, o `smtp://utente:password@host:587?tls=required` per STARTTLS |
| `DB_PASSWORD` | password dei due utenti del database, solo lettere e cifre (finisce in un URL). Vale dal primo avvio: per cambiarla dopo serve anche `alter role` |
| `APP_KEY` | chiave di Laravel |
| `MASTER_KEY` | cifra le chiavi degli enti. **Da conservare anche fuori dal server**: senza, i dati cifrati e i backup non si leggono più |

Poi:

```bash
docker compose pull
docker compose up -d
docker compose logs -f migrate api          # migrazioni, poi l'API
# il primo operatore della console (https://BASE_DOMAIN/console)
OPERATOR_PASSWORD='…almeno 12 caratteri…' docker compose run --rm --no-deps -e OPERATOR_PASSWORD api operator-add nome@example.it "Nome Cognome"
```

### Variabili facoltative

Si aggiungono allo stesso `.env` solo se servono.

| Variabile | Predefinito | Cosa |
|---|---|---|
| `APP_VERSION` | `latest` | versione delle immagini, es. `1.2.3` |
| `APP_IMAGE` | `ghcr.io/luca-martinelli-09/civica` | immagini di un altro repository, senza `-api` e `-web` |
| `DB_NAME` | `civica` | nome del database |
| `DB_USER`, `DB_OWNER` | `civica`, `civica_owner` | utente dell'API (soggetto alla Row Level Security) e utente che possiede le tabelle e fa le migrazioni: due nomi diversi |
| `MAIL_FROM_ADDRESS`, `MAIL_FROM_NAME` | `noreply@BASE_DOMAIN`, `Civica` | mittente delle email; un ente può usare server e mittente suoi (Impostazioni → Server di posta) |
| `DOMAIN_CNAME_TARGET` | `BASE_DOMAIN` | nome a cui gli enti puntano il CNAME dei loro domini propri |
| `SSO_GOOGLE_CLIENT_ID`, `SSO_GOOGLE_CLIENT_SECRET` | nessuno | accesso con Google; indirizzo di ritorno `https://BASE_DOMAIN/api/sso/callback` |
| `SSO_MICROSOFT_CLIENT_ID`, `SSO_MICROSOFT_CLIENT_SECRET` | nessuno | accesso con Microsoft, stesso indirizzo; nell'app attivare il claim facoltativo `xms_edov` nell'id token |
| `EMAIL_WEBHOOK_SECRET` | nessuno | segreto del webhook dei rimbalzi, `/api/webhooks/email` |
| `BACKUP_KEEP_DAYS` | 14 | giorni di backup da tenere |
| `LOG_LEVEL` | `info` | dettaglio dei log |
| `DB_MAX_CONNECTIONS` | 20 | connessioni al database per processo |

### File su S3 o Cloudflare R2

I file degli enti stanno nella cartella `storage/`; per tenerli in un bucket S3 o compatibile si aggiunge
al `.env`:

```ini
FILESYSTEM_DISK=s3
AWS_ACCESS_KEY_ID=…
AWS_SECRET_ACCESS_KEY=…
AWS_DEFAULT_REGION=auto
AWS_BUCKET=civica
AWS_ENDPOINT=https://ACCOUNT_ID.r2.cloudflarestorage.com
```

Questo è l'esempio di R2. Per Amazon S3 si toglie `AWS_ENDPOINT` e si mette la regione vera; per
MinIO serve anche `AWS_USE_PATH_STYLE_ENDPOINT=true`.

- Il bucket resta **privato**: i file sono cifrati e li serve sempre l'API, mai un link diretto.
- Un bucket per installazione: la pulizia notturna cancella i file che il suo database non conosce.
- Su un'installazione già in uso i file non si spostano da soli: prima si copia il contenuto di
  `storage/app/private/` nella radice del bucket (es. con `rclone`), ad app ferma.
- I backup notturni restano in `storage/backup/`, vanno copiati fuori come sotto.

`DB_NAME`, `DB_USER` e `DB_OWNER` si scelgono prima del primo avvio, solo lettere minuscole, cifre e
`_`: dopo, cambiarli nel `.env` non rinomina nulla e l'app non si collega più.

Se il primo avvio del database si ferma (nei log di `db`: `00-roles.sh: Permission denied` o un
errore di `psql`), la cartella dei dati resta inizializzata senza i ruoli e `db-init` non ripartirà
più: correggere la causa (lo script deve essere leggibile da tutti, `chmod 755 db-init/00-roles.sh`),
poi `docker compose down`, togliere la cartella `db-data/` (è ancora senza dati) e ripartire.

Aggiornamento: `docker compose pull && docker compose up -d`. Il servizio `migrate` parte prima di
API, worker e scheduler e applica le migrazioni nuove; se fallisce, gli altri non ripartono con il
codice nuovo. Per fissare una versione, `APP_VERSION=1.2.3` in `.env`.

#### Dai file della `v0.0.1` o `v0.0.2`

Lì i dati stavano in volumi di Docker e Caddy era il servizio `caddy`. Con i file nuovi il database
partirebbe vuoto, quindi prima si copiano i dati (i volumi restano come copia di riserva). Nel
`.env` vanno aggiunti i nomi di allora: `DB_NAME=gestionale`, `DB_USER=app_user` e
`DB_OWNER=app_owner`.

```bash
docker compose down                        # ancora con i file vecchi; mai con -v
# poi si copiano i file nuovi; <progetto> è il prefisso in `docker volume ls`
for v in db-data storage caddy-data caddy-config; do
  docker run --rm -v "<progetto>_$v:/from:ro" -v "$PWD/$v:/to" alpine cp -a /from/. /to/
done
docker compose up -d
```

Con il tunnel, anche i *public hostname* passano da `caddy:80` a `civica:80`.

### DNS e certificati

- record A/AAAA di `BASE_DOMAIN` e di `*.BASE_DOMAIN` verso il server;
- gli enti con un dominio proprio lo puntano con un CNAME a `BASE_DOMAIN` (o a
  `DOMAIN_CNAME_TARGET`, se impostato: serve un record A anche per lui).

Caddy prende il certificato del dominio principale all'avvio e quelli di ogni sottodominio o
dominio proprio al primo accesso, solo se l'API li riconosce (`/api/tls-ask`): nessuno può far
emettere certificati per nomi a caso.

### Rete e IP dei client

Solo Caddy espone porte sul server: API, pagine, database e servizio PDF si raggiungono solo dagli
altri container. Per questo l'API accetta l'IP del client (per limiti e registro) da qualunque
indirizzo privato (`TRUST_PROXY` nel compose): non pubblicare la sua porta 3110, o chiunque sulla
rete locale potrebbe dichiararne uno falso.

### Con Cloudflare Zero Trust (tunnel)

Variante senza porte aperte sul server: `cloudflared` apre un tunnel in uscita verso Cloudflare,
che fa l'HTTPS e porta le richieste a Caddy in HTTP. Caddy non pubblica porte e non chiede
certificati (`Caddyfile.cloudflare`).

1. Il dominio deve essere su Cloudflare (DNS gestito lì).
2. Zero Trust → Networks → Tunnels → crea un tunnel di tipo `cloudflared` e copia il token in
   `CLOUDFLARE_TUNNEL_TOKEN` nel `.env`.
3. Nel tunnel, due *public hostname* verso il servizio HTTP `civica:80`: `BASE_DOMAIN` e
   `*.BASE_DOMAIN`. Cloudflare crea i record DNS proxied; il certificato Universal copre un solo
   livello di sottodominio, cioè proprio `<ente>.BASE_DOMAIN`.
4. Avvio: `docker compose -f compose.yaml -f compose.cloudflare.yaml up -d`, oppure
   `COMPOSE_FILE=compose.yaml:compose.cloudflare.yaml` nel `.env` e i soliti `docker compose …`.

IP dei client: Caddy si fida solo di `cloudflared` (rete interna), prende l'IP reale da
`Cf-Connecting-Ip` e lo passa all'API come unico valore di `X-Forwarded-For`, con
`X-Forwarded-Proto: https` di Cloudflare (cookie `Secure` e indirizzi delle pagine ne dipendono).

Limiti e accortezze:

- i **domini propri degli enti** col solo tunnel non
  funzionano: servono Cloudflare for SaaS (custom hostname, con `DOMAIN_CNAME_TARGET` sul
  *fallback origin*) oppure la variante normale con Caddy e on-demand TLS. Per ogni dominio:
  1. nel tunnel, una regola per quell'host verso `http://civica:80`;
  2. nel back-office dell'ente, Impostazioni → Domini → aggiungi il dominio;
  3. nel DNS del dominio, il CNAME e il record TXT `_verification.<dominio>` con il valore
     `civica-verification=…` mostrato lì, poi «Verifica». Fino ad allora l'app risponde 404;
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

Sono cartelle accanto a `compose.yaml`, create al primo avvio:

| Cartella | Contenuto |
|---|---|
| `db-data/` | PostgreSQL 18. Non si copia ad app accesa: per il backup si usa `pg_dump` |
| `storage/` | file degli enti (`app/`, se non sono su S3) e backup notturni di ogni ente (`backup/`, `BACKUP_KEEP_DAYS` giorni) |
| `caddy-data/`, `caddy-config/` | certificati e stato di Caddy |

Lo scheduler scrive i backup per ente ogni notte, ma restano sul server: vanno copiati fuori sede
(es. `restic` o `rclone` sulla cartella `storage/`), insieme a un `pg_dump` completo del database.
Senza `MASTER_KEY` i dati cifrati e i backup non si leggono: va conservata fuori dal server.

## Prima dei dati reali

Restano dal piano (F14): approvazione di DPA, termini e DPIA, test di intrusione sull'ambiente di
produzione, monitoraggio con avvisi.

# MCP e chiavi dell'API: livelli di accesso per area

Chi collega un assistente (client OAuth del server MCP, `src/mcp.rs`) sceglie nella pagina
`/autorizza` un livello per ogni area: **Nessuno**, **Lettura** o **Scrittura**. Il consenso si
salva in `oauth_grant.levels` (jsonb `{area: "none" | "read" | "write"}`); lo `scope` del token
(RFC 6749) resta `read` o `write` e dice solo se c'è almeno un'area in scrittura.

Regole, in `actions::oauth::allows` e applicate a ogni chiamata interna di un tool MCP (anche
`search_persons`, `get_person`, `overdue_installments`… e di nuovo nell'estrattore
`CurrentAccount`):

- una GET vuole almeno **Lettura** nell'area del percorso, gli altri metodi **Scrittura**;
- un'area a **Nessuno** è chiusa anche in lettura;
- `list_operations` elenca solo le operazioni permesse;
- sopra il consenso valgono sempre i permessi dei ruoli dell'account, i percorsi bloccati
  (`BLOCKED` in `mcp.rs`) e l'esclusione di dati sanitari e tutela;
- il client non riceve mai più di quanto chiede: se chiede solo `read`, la scrittura concessa
  diventa lettura.

Le autorizzazioni date prima dei livelli (`levels` vuoto) valgono col loro `scope` in ogni area:
`read` → Lettura ovunque, `write` → Scrittura ovunque (`GRANT_LEVELS`).

Impostazioni › Assistenti AI (MCP) (`web/src/routes/(app)/impostazioni/mcp`, permesso
`api_key.manage`) mostra l'indirizzo del server (`https://<dominio>/api/mcp`), come collegarlo e gli
assistenti collegati da tutti gli account (`GET /oauth/connections`), che da lì si revocano
(`DELETE /oauth/connections/{id}`); i propri ognuno li trova in Sicurezza (`/oauth/grants`). Come
tutto `/oauth`, questi percorsi sono chiusi agli assistenti e alle chiavi.

## Chiavi dell'API

Le chiavi (`Authorization: Bearer gak_…`, Impostazioni › API pubblica) usano le stesse aree e
la stessa tabella: ogni chiave ha un livello per area in `api_key.levels` (jsonb, stesso vincolo di
`oauth_grant.levels`). Oltre a `/v1`, una chiave chiama l'API interna delle pagine (`/api/…`):

- la richiesta gira **come l'account che ha creato la chiave** (`api_key.created_by_account_id`),
  col meccanismo dei tool MCP (`mcp::CALL`, `actions::api_keys::through` dentro
  `tenancy::resolve_tenant`): RLS e `act_as` di quell'account, i permessi dei suoi ruoli, sopra il
  livello della chiave nell'area del percorso (controllato prima dell'handler, 403);
- se l'account è disattivato o non ha più `api_key.manage`, la chiave non vale più (401);
- stessi percorsi bloccati di MCP (`/auth`, `/oauth`, `/mcp`, `/public`, `/sso`, `/safeguarding*`,
  le scritture su `/me`) più `/api-keys` (una chiave non crea chiavi); dati sanitari e tutela
  esclusi (`permissions::has`), qualunque ruolo abbia l'account;
- solo Bearer: una richiesta con la chiave **e** il cookie della sessione è un 400
  (`api_key.invalid`), una chiave sbagliata è un 401 e non ripiega mai sulla sessione; per una
  richiesta con la chiave la sessione delle pagine non parte (`PageSession` in `routes/mod.rs`):
  niente cookie `sid` né righe in `sessions`, così un client che tiene i cookie non si fa
  rifiutare la chiamata dopo;
- 120 richieste al minuto per chiave (`platform.rate_limit`, `api_key|<id>`), contate a parte da
  quelle di `/v1`;
- una riga `api_key` nel registro per ogni richiesta (autore l'account, `entity_id` la chiave,
  `after` con nome della chiave, metodo, percorso e stato), anche se fallisce.

Regole alla creazione: un'area in scrittura solo da un amministratore (permesso `role.manage`,
altrimenti 403) e con una scadenza entro un anno (altrimenti 400); le chiavi in sola lettura
hanno la scadenza facoltativa. Le chiavi di prima dei livelli hanno `levels` vuoto e i loro
`scopes` (`enrollments.read`, `offers.read`). Le nuove richiedono almeno Lettura in Iscrizioni e attività per `/v1`.
Anche su `/v1` ogni chiave con titolare richiede un account attivo, `api_key.manage` e il permesso della risorsa. Le iscrizioni richiedono `person.read`, le offerte `person.read` oppure `offer.read`. Si applicano la portata RLS del titolare e il filtro sulle offerte per i ruoli limitati alle proprie attività.
Solo le chiavi storiche prive di titolare con `levels` vuoto e ambiti espliciti restano utilizzabili nei rispettivi ambiti su `/v1`. Non aprono l'API interna. Inventariarle e sostituirle con chiavi di account dedicati.

## Aree e percorsi

La tabella è `AREAS` in `src/actions/oauth.rs`, l'unico posto da cambiare. Si confronta per
segmenti (`*` è un segmento qualunque, es. l'id) e vale il percorso più lungo che combacia: così
`/persons/{id}/charges` è contabilità anche se `/persons` è anagrafica. Un percorso che non è in
nessuna area è di **Impostazioni**.

Le sotto-risorse nate dai verbi (`docs/sub-resource-routes.md`, es. `/invoice-drafts/{id}/issuance`,
`/person-relations/{id}/ending`, `/bank/imports`) stanno sotto il percorso del padre e restano
nella sua area: nessuna delle 137 rotte cambiate ha cambiato area (lo controlla anche il test
`aree_dei_percorsi`). I tool generici (`list_operations`, `describe_operation`, `call_operation`)
leggono il contratto, quindi vedono già i percorsi nuovi; `/v1` è rimasto com'era.

| Area (`chiave`) | Percorsi |
|---|---|
| Anagrafica (`registry`) | `/persons`, `/organizations`, `/parties`, `/person-relations`, `/person-relationships`, `/organization-relations`, `/relation-types`, `/relationship-types`, `/guardianships`, `/contact-points`, `/contact-logs`, `/contact-channels`, `/tags`, `/notes`, `/merges`, `/trash`, `/search`, `/tax-code`, `/standing-groups`, `/standing-group-members` |
| Tesseramento (`membership`) | `/memberships`, `/membership-applications`, `/membership-types`, `/membership-status-rules`, `/members`, `/cards`, `/affiliation-bodies`, `/insurance-policies`, `/bodies`, `/governance`, `/persons/*/cards` |
| Iscrizioni e attività (`activities`) | `/enrollments`, `/offers`, `/offer-types`, `/offer-schedules`, `/occurrences`, `/seasons`, `/units`, `/unit-types`, `/structure`, `/teaching`, `/engagements`, `/staff-hours`, `/staff-roles`, `/staff-thresholds`, `/volunteer-coverage`, `/checkin-lists`, `/checkin-accesses`, `/conditions`, `/holidays`, `/places`, `/offices`, `/projects`, `/tasks`, `/task-files`, `/task-statuses`, `/practices`, `/practice-types`, `/persons/*/enrollments`, `/persons/*/passes`, `/persons/*/register` |
| Prenotazioni (`bookings`) | `/bookings`, `/bookable-spaces`, `/spaces`, `/space-closures`, inventario e prestiti (`/assets`, `/asset-*`, `/inventory-sessions`, `/loan-requests`) |
| Contabilità (`accounting`) | `/movements`, `/payments`, `/charges`, `/installments`, `/installment-plans`, `/bank`, `/cash`, `/cash-accounts`, `/cash-entries`, `/cash-transfers`, `/billing-documents`, `/fiscal`, `/fiscal-documents`, `/invoices`, `/invoice-drafts`, `/document-issuances`, `/estimates`, `/expenses`, `/expense-claims`, `/donations`, `/revenue`, `/revenue-categories`, `/revenue-natures`, `/cost-centers`, `/price-lists`, `/price-rules`, `/payee-accounts`, `/payout-batches`, `/tax-rules`, `/compensations`; di una persona `charges`, `credit`, `payments`, `payee-account`, `tax-summary`, `expense-claims`, `compensation-declaration`; di un'organizzazione `charges`, `estimates`, `invoices`, `payments`; `/parties/*/estimates`, `/parties/*/invoices`, `/offers/*/prices`, `/memberships/*/fees` |
| Documenti (`documents`) | `/documents`, `/document-requests`, `/document-templates`, `/document-types`, `/issued-documents`, `/notices`, `/email-notices`, `/persons/*/documents`, `/persons/*/issued-documents` |
| Esportazioni (`exports`) | `/exports`, `/export-runs`, `/document-bundles`, `/export-templates`, `/queries` (anche i tool `query_catalog` e `query_data`), `/lists`, `/imports`, `/import-mappings`, `/tenant-export`, `/persons/export`, `/persons/import`, `/persons/labels`, `/persons/*/data-export` |
| Impostazioni (`settings`) | tutto il resto: `/accounts`, `/roles`, `/role-assignments`, `/config`, `/tenant`, `/legal-entities`, `/branding`, `/domains`, `/webhooks`, `/api-keys`, `/custom-fields`, `/option-lists`, `/consent-kinds`, `/terms`, `/me`, `/home`, `/notifications`, `/portal`… |

Le **richieste pronte** degli elenchi (persone, soci, prima nota, RASD…) sono nel campo `q` di `GET /lists`:
si passano così come sono a `query_data`, o si modificano. `/lists` è nell'area
Esportazioni come `/queries`, perché gli elenchi contengono anche contabilità e tesseramento: chi ha la
sola Anagrafica non li legge (fino al 16/12/2026 era il contrario).

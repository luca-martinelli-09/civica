# MCP: livelli di accesso per area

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

## Aree e percorsi

La tabella è `AREAS` in `src/actions/oauth.rs`, l'unico posto da cambiare. Si confronta per
segmenti (`*` è un segmento qualunque, es. l'id) e vale il percorso più lungo che combacia: così
`/persons/{id}/charges` è contabilità anche se `/persons` è anagrafica. Un percorso che non è in
nessuna area è di **Impostazioni**.

| Area (`chiave`) | Percorsi |
|---|---|
| Anagrafica (`registry`) | `/persons`, `/organizations`, `/parties`, `/person-relations`, `/person-relationships`, `/organization-relations`, `/relation-types`, `/relationship-types`, `/guardianships`, `/contact-points`, `/contact-logs`, `/contact-channels`, `/tags`, `/notes`, `/merges`, `/trash`, `/search`, `/tax-code`, `/lists`, `/standing-groups`, `/standing-group-members` |
| Tesseramento (`membership`) | `/memberships`, `/membership-applications`, `/membership-types`, `/membership-status-rules`, `/members`, `/cards`, `/affiliation-bodies`, `/insurance-policies`, `/bodies`, `/governance`, `/network`, `/network-memberships`, `/persons/*/cards` |
| Iscrizioni e attività (`activities`) | `/enrollments`, `/offers`, `/offer-types`, `/offer-schedules`, `/occurrences`, `/seasons`, `/units`, `/unit-types`, `/structure`, `/teaching`, `/engagements`, `/staff-hours`, `/staff-roles`, `/staff-thresholds`, `/volunteer-coverage`, `/checkin-lists`, `/checkin-accesses`, `/conditions`, `/holidays`, `/places`, `/offices`, `/projects`, `/tasks`, `/task-files`, `/task-statuses`, `/practices`, `/practice-types`, `/persons/*/enrollments`, `/persons/*/passes`, `/persons/*/register` |
| Prenotazioni (`bookings`) | `/bookings`, `/bookable-spaces`, `/spaces`, `/space-closures`, inventario e prestiti (`/assets`, `/asset-*`, `/inventory-sessions`, `/loan-requests`) |
| Contabilità (`accounting`) | `/movements`, `/payments`, `/charges`, `/installments`, `/installment-plans`, `/bank`, `/cash`, `/cash-accounts`, `/cash-entries`, `/cash-transfers`, `/billing-documents`, `/fiscal`, `/fiscal-documents`, `/invoices`, `/invoice-drafts`, `/estimates`, `/expenses`, `/expense-claims`, `/donations`, `/revenue`, `/revenue-categories`, `/revenue-natures`, `/cost-centers`, `/price-lists`, `/price-rules`, `/payee-accounts`, `/payout-batches`, `/tax-rules`, `/compensations`; di una persona `charges`, `credit`, `payments`, `payee-account`, `tax-summary`, `expense-claims`, `compensation-declaration`; di un'organizzazione `charges`, `estimates`, `invoices`, `payments`; `/parties/*/estimates`, `/parties/*/invoices`, `/offers/*/prices`, `/memberships/*/fees` |
| Documenti (`documents`) | `/documents`, `/document-requests`, `/document-templates`, `/document-types`, `/issued-documents`, `/notices`, `/email-notices`, `/persons/*/documents`, `/persons/*/issued-documents` |
| Esportazioni (`exports`) | `/exports`, `/export-runs`, `/export-templates`, `/queries` (anche i tool `query_catalog` e `query_data`), `/imports`, `/import-mappings`, `/tenant-export`, `/persons/export`, `/persons/import`, `/persons/labels` |
| Impostazioni (`settings`) | tutto il resto: `/accounts`, `/roles`, `/role-assignments`, `/config`, `/tenant`, `/legal-entities`, `/branding`, `/domains`, `/webhooks`, `/api-keys`, `/custom-fields`, `/option-lists`, `/consent-kinds`, `/terms`, `/me`, `/home`, `/notifications`, `/portal`… |

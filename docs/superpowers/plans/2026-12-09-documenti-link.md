# Documenti delle persone come link — piano

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** un documento della persona può avere un link `https://` al posto del file, e lo staff può nasconderlo dal portale.

**Architecture:** due colonne su `person_document` (`link_url`, `portal_hidden`), una nuova azione
`documents::update` (`PUT /documents/{document}`), `actions::documents::list` che sa per chi
elenca (back-office o portale) e le regole del file in `actions::document_files`. Web: le due
`documents-card.svelte`.

**Tech Stack:** Laravel Rust 0.1.4, PostgreSQL con RLS, utoipa, SvelteKit + shadcn-svelte, paraglide.

**Spec:** `docs/superpowers/specs/2026-12-09-documenti-link-design.md`

## Global Constraints

- Ramo `feat/documenti-link` nel worktree `../gestionale-asd-laravel-link`; niente push né merge senza l'ok di Luca.
- Solo `https://` con un host, fino a 2048 caratteri; codice d'errore `document.link_invalid`.
- File oppure link: codice `document.file_or_link`.
- Link nel web: `target="_blank" rel="noopener noreferrer"`.
- Migrazioni corrette sul posto (`0003_persone.rs`), mai migrazioni nuove; database di sviluppo `gestionale` mai toccato senza backup e ok di Luca.
- Commenti e commit in italiano, convenzionali, con `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Dopo ogni modifica al contratto: `ops/cargo.sh run -q -- openapi > web/src/lib/api/openapi.json` e `npm --prefix web run gen:api`.
- Messaggi del web in `web/messages/{it,en,de}.json`; ogni codice d'errore nuovo ha `error_<codice con _>` nelle tre lingue (`npm --prefix web run check:i18n`).

## Review Focus

1. Link con spazi intorno (`"  https://drive.google.com/x "`) → si salva tagliato, non si rifiuta.
2. Link vuoto `""` nel `PUT` → equivale a `null` (toglie il link), non è un 400.
3. `javascript:`, `http://`, `https://` senza host → 400 `document.link_invalid`; `HTTPS://Drive.Google.com/x` si accetta e si salva come lo normalizza `reqwest::Url` (`https://drive.google.com/x`), così passa anche il vincolo del database.
4. Documento nascosto: dal portale anche il caricamento del file dà 404, non solo la lettura.
5. Segreteria senza `health_data.read` su un documento particolare: `link_url` è `null` nell'elenco, ma il `PUT` di chi ha `person.write` funziona.

---

### Task 1: link e spunta nel back-office (API)

**Files:**
- Modify: `database/migrations/0003_persone.rs` (tabella `person_document`)
- Create: `ops/dev-db-document-links.sql`
- Modify: `src/models/person_document.rs`, `src/error.rs`, `src/actions/documents.rs`,
  `src/actions/document_files.rs`, `src/http/handlers/documents.rs`,
  `src/http/handlers/person_documents.rs`, `src/http/handlers/document_files.rs`,
  `src/http/handlers/portal_person_documents.rs`, `src/routes/api.rs`
- Modify: `web/src/lib/api/openapi.json`, tipi generati, `web/messages/{it,en,de}.json` (solo i due `error_document_*`)
- Test: `tests/it/documenti.rs`

**Interfaces:**
- Produces: colonne `person_document.link_url text null`, `person_document.portal_hidden boolean not null default false`, vincolo `person_document_link_check`.
- Produces: `AppError::LinkInvalid` → `document.link_invalid`, `AppError::FileOrLink` → `document.file_or_link`, entrambi 400.
- Produces: `PUT /documents/{document}`, operationId `documents.update`, corpo `DocumentUpdate { link_url: Option<String>, portal_hidden: bool }`, risposta 204; 400 coi due codici sopra, 404.
- Produces: `actions::documents::PersonDocument` con `link_url: Option<String>` e `portal_hidden: bool`.
- Produces: `pub(crate) enum Audience { Staff { health: bool }, Portal }` in `actions/documents.rs`; `list(person: Uuid, locale: &str, audience: Audience)`.
- Produces: `document_files::document(id) -> Result<DocumentRef, AppError>` con `struct DocumentRef { person_id: Uuid, special: bool, status: String, portal_hidden: bool, has_link: bool }` (prende il posto della tupla; aggiornare i tre chiamanti).

- [ ] **Step 1: test che falliscono** in `tests/it/documenti.rs`, nuovo `#[laravel::test] async fn documento_come_link`:
  - tipo `modulo-tesseramento` (`common`, senza scadenza), documento di una persona;
  - `PUT /api/documents/{doc}` con `{"link_url": "  https://drive.google.com/file/d/abc/view ", "portal_hidden": false}` → 204; l'elenco ha `link_url == "https://drive.google.com/file/d/abc/view"` e `portal_hidden == false`;
  - `link_url` uguale a `"javascript:alert(1)"`, `"http://drive.google.com/x"`, `"https://"` → 400 `document.link_invalid`; `"x".repeat(2050)` dopo `https://a.it/` → 400;
  - `"HTTPS://Drive.Google.com/x"` → 204 e nell'elenco `https://drive.google.com/x`;
  - `{"link_url": "", "portal_hidden": false}` → 204 e `link_url` nullo nell'elenco;
  - file caricato (`PDF`, helper `file`) poi `PUT` con un link → 400 `document.file_or_link`;
  - su un altro documento: link messo, poi `PUT .../file?name=a.pdf` → 400 `document.file_or_link`;
  - tipo `special`: documento con link; un account con ruolo `["person.read", "person.write"]` (come in `tests/it/campi.rs:174`) vede `link_url` nullo, chi ha tutti i permessi lo vede.
- [ ] **Step 2:** `ENV_FILE=.env.testing ops/cargo.sh test documento_come_link` → FAIL (404 sul `PUT`).
- [ ] **Step 3: migrazione** in `0003_persone.rs`: `table.text("link_url").nullable()`, `table.boolean("portal_hidden").default(false)`, `table.check("person_document_link_check", db::raw!("link_url is null or (link_url ~ '^https://[^/?#[:space:]]+' and length(link_url) <= 2048)"))`. `ops/dev-db-document-links.sql`: gli stessi `alter table … add column … / add constraint` in una transazione, con in testa il commento "solo con un backup e l'ok di Luca" (vedi `ops/dev-db-consent-kinds.sql` per la forma).
- [ ] **Step 4: modello** `PersonDocument`: `pub link_url: Option<String>`, `#[default] pub portal_hidden: bool`.
- [ ] **Step 5: errori** in `src/error.rs`: le due varianti, i codici, nella lista dei 400 (accanto a `ExpiryRequired`). Messaggi: it "Il link deve iniziare con https://." / "Un documento ha un file oppure un link, non tutti e due."; en "The link must start with https://." / "A document has either a file or a link, not both."; de "Der Link muss mit https:// beginnen." / "Ein Dokument hat entweder eine Datei oder einen Link, nicht beides."
- [ ] **Step 6: `documents::update`** in `src/http/handlers/documents.rs`, `#[utoipa::path(put, path = "/documents/{document}", …)]`, `PersonDocumentPolicy::update`, corpo `crate::http::Valid<DocumentUpdate>`. Il link: `trim`, vuoto → `None`, altrimenti `reqwest::Url::parse`, schema `https`, `host_str()` presente, lunghezza ≤ 2048, si salva `url.as_str()`. Con un link e un file in `media` (`media::first(Collection::DocumentFile, id)`) → `FileOrLink`. `update!` dei due campi. Registrare in `src/routes/api.rs` accanto a `documents::destroy`.
- [ ] **Step 7: `list`** con `Audience`: colonne `case when t.privacy_class = 'special' and not $5 then null else d.link_url end as link_url`, `d.portal_hidden`; `where … and not ($6 and d.portal_hidden)`. `$5` = `health` (true nel portale), `$6` = portale. `person_documents::index` passa `Audience::Staff { health: permissions::has(current.id, HEALTH_DATA_READ).await? }`, il portale `Audience::Portal`.
- [ ] **Step 8: file oppure link** nei due handler che caricano (`document_files::update`, `portal_document_files::update`), con `DocumentRef.has_link` → `FileOrLink` prima di `store`.
- [ ] **Step 9:** test → PASS; `ops/cargo.sh run -q -- openapi > web/src/lib/api/openapi.json`, `npm --prefix web run gen:api`, `npm --prefix web run check:i18n`.
- [ ] **Step 10: commit** `feat: link nei documenti delle persone`.

### Task 2: documenti nascosti nel portale

**Files:**
- Modify: `src/http/handlers/portal_document_files.rs`
- Test: `tests/it/documenti.rs`

**Interfaces:**
- Consumes: `DocumentRef.portal_hidden`, `Audience::Portal`, `PUT /documents/{document}` (Task 1).

- [ ] **Step 1: test che fallisce** `#[laravel::test] async fn documento_nascosto_nel_portale`: persona figlio con la mamma tutrice (come `certificato_caricato_cifrato_e_letto`), due documenti, uno con file `PDF`; `PUT` `{"link_url": null, "portal_hidden": true}` su quello col file. Dal portale (`crate::portale::account_for`): `GET /api/portal/people/{figlio}/documents` ha un solo documento; `GET` e `PUT` del file del nascosto → 404. Il back-office vede i due, con `portal_hidden == true`. `GET /api/persons?q=…` ha lo stesso `document_light` di prima (il nascosto conta).
- [ ] **Step 2:** test → FAIL (il portale ne vede due o il file è 200).
- [ ] **Step 3:** in `family_document` di `portal_document_files.rs`: `portal_hidden` → `AppError::NotFound`.
- [ ] **Step 4:** test → PASS (l'elenco filtra già da Task 1).
- [ ] **Step 5: commit** `feat: documenti nascosti nel portale`.

### Task 3: pagine

**Files:**
- Create: `web/src/lib/components/person/document-link.svelte`
- Modify: `web/src/routes/(app)/persone/[id]/documents-card.svelte`, `web/src/routes/portale/persona/[id]/documents-card.svelte`, `web/messages/{it,en,de}.json`

**Interfaces:**
- Consumes: `Schemas['PersonDocument'].link_url`, `.portal_hidden`, `Schemas['DocumentUpdate']`, `PUT /documents/{id}`.
- Produces: `document-link.svelte` con prop `url: string`: `Button variant="ghost" size="sm"` con icona `external-link`, testo `new URL(url).host`, `href={url} target="_blank" rel="noopener noreferrer"`.

- [ ] **Step 1: staff.** Nel modulo "Registra un documento": campo `doc-link` (`type="url"`, `placeholder="https://…"`) e `Checkbox` "Nascondi nel portale"; se file e link sono tutti e due compilati, errore del modulo `docs_file_or_link` senza chiamare l'API. Dopo il `POST`: se c'è un link o la spunta, `PUT /documents/{id}`; se c'è un file, il caricamento di oggi. Nella riga: `DocumentLink` se `link_url`, altrimenti `DocumentFile`; `Badge variant="outline"` `docs_hidden` se `portal_hidden`; pulsante matita (`aria-label` `docs_edit({ name })`) che apre un `FormDialog` con link e spunta precompilati e fa il `PUT`.
- [ ] **Step 2: portale.** Nella riga: `DocumentLink` se `link_url`, altrimenti `DocumentFile` come oggi.
- [ ] **Step 3: messaggi** (it / en / de): `docs_link` "Link (es. Google Drive)" / "Link (e.g. Google Drive)" / "Link (z. B. Google Drive)"; `docs_link_hint` "Al posto del file: un indirizzo che inizia con https://." / "Instead of a file: an address starting with https://." / "Statt einer Datei: eine Adresse, die mit https:// beginnt."; `docs_portal_hidden` "Nascondi nel portale" / "Hide in the portal" / "Im Portal ausblenden"; `docs_hidden` "Nascosto nel portale" / "Hidden in the portal" / "Im Portal ausgeblendet"; `docs_edit` "Modifica {name}" / "Edit {name}" / "{name} bearbeiten"; `docs_file_or_link` = il testo di `error_document_file_or_link`.
- [ ] **Step 4:** `npm --prefix web run check`, `npm --prefix web run lint`, `npm --prefix web run check:i18n` → nessun errore.
- [ ] **Step 5: commit** `feat: link e documenti nascosti nelle pagine`.

### Task 4: diario, verifiche e prova nel browser

**Files:**
- Modify: `docs/migrazione-laravel.md` (paragrafo sui documenti: le due colonne, `PUT /documents/{document}`, lo script `ops/dev-db-document-links.sql` da far girare con l'ok di Luca)

- [ ] **Step 1:** `ENV_FILE=.env.testing ops/cargo.sh test`, `ops/cargo.sh clippy --all-targets -- -D warnings`, `ops/cargo.sh fmt --check`, `ops/cargo.sh run -q -- openapi | cmp - web/src/lib/api/openapi.json` → tutto verde.
- [ ] **Step 2: database usa e getta** `gestionale_link` (creato e poi tolto), `migrate --force --database owner` e `db:seed examples` con `DB_DATABASE=gestionale_link`; API e pagine puntate lì su porte libere, senza `schedule:work`. Sul primo ente `esempio-*`: documento con link Drive e nascosto dal back-office, controllo che nel portale della famiglia non compaia e che un documento con link visibile apra la scheda nuova. Schermata.
- [ ] **Step 3:** togliere il database usa e getta; commit `docs: diario dei documenti come link`.

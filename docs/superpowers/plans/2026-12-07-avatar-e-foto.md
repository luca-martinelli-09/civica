# Media, avatar dei progetti, foto di persone e organizzazioni — piano

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** una tabella `media` polimorfica con collezioni per modello (alla spatie), in cui
passano gli allegati di oggi, e sopra di essa l'avatar dei progetti e la foto di persone e
organizzazioni, caricabile dalla segreteria e dal portale.

**Architecture:** modello `Media` con `#[morph_to] model` sul `#[morph] enum Mediable`; modulo
`src/actions/media.rs` con l'enum `Collection` (la dichiarazione delle collezioni) e le
operazioni `add`/`first`/`list`/`find`/`read`/`delete`/`clear`/`copy`/`serve`/`url`/`sweep`;
trigger sui proprietari al posto delle chiavi esterne; lavoro notturno per i file orfani. Gli
handler di oggi restano con lo stesso contratto, cambiando solo dove leggono e scrivono.

**Tech Stack:** Laravel Rust 0.1.4 (relazioni polimorfiche: `docs/model-relationships.md`,
§ Polymorphic relationships), PostgreSQL con FORCE RLS, SvelteKit + shadcn-svelte, Lucide.

**Spec:** `docs/superpowers/specs/2026-12-07-avatar-e-foto-design.md`

## Global Constraints

- Leggere `AGENTS.md`: RLS mai aggirata (niente filtri a mano su `tenant_id`, niente connessione
  `owner` per i dati), corpi JSON con `crate::http::Valid<T>`, file come
  `application/octet-stream` letti come `Bytes` (come oggi `asset_files.rs`), errori
  `{"error": {"code", "detail"}}`, commenti e commit in italiano, convenzionali.
- Migrazioni corrette sul posto, nessuna migrazione nuova: `media` nasce in
  `database/migrations/0010_comunicazioni_e_dati.rs`; le tabelle `person_document_file`
  (`0003_persone.rs`), `task_file` (`0008_organi_e_staff.rs`), `asset_file`
  (`0009_inventario.rs`), `expense_attachment` (`0005_economia.rs`) si tolgono dai loro file.
  Nomi di vincoli e indici espliciti; ciò che il builder non fa (trigger, indice parziale) con
  `tx.query(..).statement()` e un commento.
- Collezioni, esattamente (modello · collezione · uno solo · tipi · massimo · disco):
  `person_document`·`file`·sì·PDF/JPEG/PNG/WebP/HEIC·10 MB·`documenti`;
  `asset`·`files`·no (max 30)·come sopra·10 MB·`beni`;
  `expense`·`attachment`·sì·qualunque (il `Content-Type` della richiesta)·nessun limite oltre
  quello del corpo·`spese`; `task`·`files`·no (max 30)·come i documenti·10 MB·`cose-da-fare`;
  `project`·`avatar`·sì·PNG/JPEG/WebP·512 KB (`512 * 1024`)·`foto`;
  `person`·`photo` e `organization`·`photo`: come `avatar`.
- Errori: i file di oggi tengono i loro (`document.file_invalid` con `detail`, stessi testi);
  le immagini `image.invalid` (400, nuovo `AppError::ImageInvalid`); colore
  `project.color_invalid`, icona `project.icon_invalid` (400).
- Colore `^#[0-9a-f]{6}$` (minuscolo), vincolo `project_color_check`. Icone: solo i nomi di
  `ICONS` in `src/actions/project_avatar.rs`.
- Indirizzi delle immagini: `"/api/<risorsa>/<id>/<image|photo>?v=<media id>"`, nullo senza
  immagine. Risposta del `GET` di un'immagine: tipo dai byte,
  `Cache-Control: private, max-age=31536000, immutable`. Gli allegati di oggi tengono le loro
  intestazioni.
- Permessi: progetti `project.manage` (scrivere), `project.read` (leggere); persone e
  organizzazioni `person.write` / `person.read`; portale `crate::actions::portal::visible(me, person)`.
- `crate::support::EXPORT_FORMAT` passa a `3` (commento: allegati e immagini nella tabella `media`).
- Dopo ogni task: `ops/cargo.sh run -q -- openapi` uguale a `web/src/lib/api/openapi.json`
  (nei task 1-2 byte per byte, il contratto non cambia; dal task 3 cambia apposta: copiarlo e
  `npm --prefix web run gen:api`); `ENV_FILE=.env.testing ops/cargo.sh test`,
  `ops/cargo.sh clippy --all-targets -- -D warnings`, `ops/cargo.sh fmt`. La sonda
  `tests/it/sonda.rs` resta verde.
- Mai il database `gestionale` nei test o nelle prove: solo `gestionale_test` e gli enti `esempio-*`.

## Review Focus

1. Cancellazione del proprietario: togliere un documento che ha il file → nessuna riga di `media`
   resta con quel `model_id` (trigger su `person_document`). Una persona con documenti non si
   cancella (FK non a cascata): la pulizia passa dall'anonimizzazione.
2. Collezione da un file sola: due caricamenti di fila sullo stesso documento → una riga, il
   file vecchio tolto dal disco; l'indice unico parziale rifiuta una seconda riga scritta a mano.
3. Lo stesso `id` di un media usato con un altro proprietario (`/assets/{a}/files/{id di un file
   di b}`, o di un file di una cosa da fare) → 404, mai il file dell'altro.
4. Il lavoro notturno non tocca un file più giovane di un giorno, né i file di `immagini`,
   `esportazioni`, `import`.
5. Immagini: 600 KB, un SVG, un PDF rinominato `.png` → 400 `image.invalid`, nessun file
   scritto; dal portale una persona di un'altra famiglia → 404 per caricare e per vedere.

---

### Task 1: La tabella `media` e il modulo delle collezioni

**Files:**
- Modify: `database/migrations/0010_comunicazioni_e_dati.rs` (tabella, indici, vincoli,
  funzione e trigger), `database/migrations/0011_isolamento_e_audit.rs` (`media` nella lista
  delle tabelle senza audit, accanto ai file di oggi)
- Create: `src/models/media.rs` (registrare in `src/models/mod.rs`), `src/actions/media.rs`
  (in `src/actions/mod.rs`), `tests/it/media.rs` (in `tests/it/main.rs`)
- Modify: `src/error.rs` (`ImageInvalid`), `src/schedule.rs` (lavoro `media-orfani`),
  `tests/it/schema.rs` (`media` nell'elenco delle tabelle)
- Modify: `src/actions/document_files.rs` (`sniff` resta lì ed è usato da `media`)

**Interfaces — Produces:**
- Tabella `media`: `tenant_id`, `id uuid`, `model_type text`, `model_id uuid` (con
  `uuid_morphs("model")`), `collection text`, `file_name text` (1..200,
  `media_file_name_check`), `content_type text`, `size_bytes integer null` e `> 0`
  (`media_size_bytes_check`), `sha256 text null` (nulli solo nei giustificativi delle spese
  caricati prima, che non li avevano; ogni caricamento nuovo li scrive),
  `encrypted boolean default false`, `custom_properties jsonb default '{}'` (solo un oggetto,
  `media_custom_properties_check`: `jsonb_typeof(custom_properties) = 'object'`; nel modello
  `serde_json::Value`, come `attrs` di `PersonDocument`; non esce nel contratto), `path text`,
  `uploaded_by_account_id uuid null` (FK ad `account` come le tabelle di oggi), `created_at`.
  `media_collection_check`: `(model_type, collection)` fra le sette coppie dei vincoli globali.
  Indice `media_tenant_id_model_idx` su `(tenant_id, model_type, model_id, collection)`;
  indice unico parziale `media_single_key` sugli stessi campi `where collection <> 'files'`.
- Funzione `media_owner_deleted()` e un trigger `media_owner_deleted` `after delete for each row`
  su `person_document`, `asset`, `expense`, `task`, `project`, `person`, `organization`, che
  toglie le righe di `media` con `model_type = TG_ARGV[0]` e `model_id = old.id`.
- `src/models/media.rs`: `#[morph] pub enum Mediable { PersonDocument(..), Asset(..),
  Expense(..), Task(..), Project(..), Person(..), Organization(..) }` (i nomi morph di default
  coincidono con `model_type`); `#[model(table = "media")] pub struct Media` con i campi della
  tabella, `model_type: MorphType<Mediable>`, `#[morph_to] model: MorphTo<Mediable>`.
- `src/actions/media.rs`:
  - `pub enum Collection { DocumentFile, AssetFiles, ExpenseAttachment, TaskFiles,
    ProjectAvatar, PersonPhoto, OrganizationPhoto }` con `fn model_type(self) -> &'static str`,
    `fn name(self) -> &'static str`, `fn single(self) -> bool`, `fn disk(self) -> &'static str`,
    `fn check(self, bytes: &[u8], declared: Option<&str>) -> Result<&'static str|String, AppError>`
    (il tipo; i limiti e gli errori della tabella dei vincoli globali).
  - `pub const IMAGE_MAX_BYTES: usize = 512 * 1024;`, `pub const MAX_FILES: u64 = 30;`
  - `pub async fn add(c: Collection, owner: Uuid, file_name: &str, bytes: &[u8],
    declared_type: Option<&str>, encrypt: bool, by: Option<Uuid>) -> Result<Media, AppError>` —
    controlla, conta (`MAX_FILES`, con il testo d'errore di oggi), cifra di nuovo se `encrypt`
    (contesto `person_document.file`, spostato da `document_files.rs`), `crate::files::put`,
    inserisce; nelle collezioni da uno toglie prima la riga vecchia e `files::forget` del suo file.
  - `pub async fn first(c, owner: Uuid) -> laravel::Result<Option<Media>>`,
    `pub async fn list(c, owner: Uuid) -> laravel::Result<Vec<Media>>` (dal più recente),
    `pub async fn find(c, owner: Uuid, id: Uuid) -> Result<Media, AppError>` (`NotFound` se il
    media non è di quel proprietario e collezione).
  - `pub async fn read(m: &Media) -> Result<Vec<u8>, AppError>` (decifra, anche la seconda volta).
  - `pub async fn delete(m: Media) -> laravel::Result<()>`, `pub async fn clear(c, owner: Uuid)`.
  - `pub async fn copy(m: &Media, owner: Uuid) -> Result<Media, AppError>` (file nuovo).
  - `pub fn url(base: &str, m: Option<&Media>) -> Option<String>` → `"{base}?v={id}"`.
  - `pub async fn serve_image(m: &Media) -> Result<Response, AppError>` (intestazioni dei vincoli).
  - `pub async fn sweep() -> laravel::Result<usize>` — per l'ente corrente: i file sotto
    `enti/{tenant}/{documenti|beni|spese|cose-da-fare|foto}` senza riga in `media` e con
    `laravel::storage::last_modified` più vecchio di 24 ore; li toglie e dice quanti.
- `src/schedule.rs`: `media-orfani` ogni notte, per ogni ente con `tenancy::run`,
  `without_overlapping`.

- [ ] **Test unitari** in `media.rs`: `ProjectAvatar.check` accetta un PNG minimo, rifiuta 600 KB,
  `<svg`, `%PDF`, il vuoto (`image.invalid`); `AssetFiles.check` accetta `%PDF`, rifiuta
  `<html>` (`document.file_invalid`); `url("/api/projects/x/image", Some(&m))` =
  `/api/projects/x/image?v=<m.id>`.
- [ ] **Test d'integrazione** `tests/it/media.rs`: `add` due volte su `PersonPhoto` → una riga e
  un file sul disco; cancellare la persona → nessuna riga; cancellare una persona con un
  documento con file → nessuna riga (catena); `media_single_key` rifiuta una seconda riga
  inserita in SQL; `media_collection_check` rifiuta `('asset', 'photo')`; `media_custom_properties_check` rifiuta `'[]'` e una riga nuova ha `{}`; `sweep` toglie un
  file orfano vecchio (data di modifica portata indietro, o soglia passata come parametro a una
  `sweep_older_than(dur)` interna) e lascia uno appena scritto.
- [ ] Implementare; test, clippy, fmt, contratto invariato; commit
  `feat: tabella media con collezioni per modello`.

### Task 2: Gli allegati di oggi passano a `media`

**Files:**
- Modify: `src/actions/document_files.rs`, `src/http/handlers/document_files.rs` (e il portale
  dei documenti se legge il file), `src/actions/documents.rs` (la sottoquery di `file_name`),
  `src/actions/gdpr.rs`, `src/http/handlers/asset_files.rs`, `src/http/handlers/task_files.rs`,
  `src/http/handlers/project_tasks.rs` (`destroy`: basta il trigger e `media::clear`),
  `src/http/handlers/expense_attachments.rs`, `src/http/handlers/expenses.rs` (la join su
  `expense_attachment`), `src/commands.rs` (`files:from-database`: via le quattro righe),
  `src/support/mod.rs` (`EXPORT_FORMAT = 3`)
- Delete: `src/models/person_document_file.rs`; `AssetFile` da `src/models/asset.rs`,
  `TaskFile` da `src/models/task.rs`, `ExpenseAttachment` da `src/models/ledger.rs`; le quattro
  tabelle dalle migrazioni e dalla lista di `0011_isolamento_e_audit.rs`; da `tests/it/schema.rs`
- Test: `tests/it/documenti.rs` (usa `PersonDocumentFile` → `Media`), più i test esistenti di
  beni, spese, cose da fare

**Interfaces — Consumes:** Task 1. **Produces:** nessuna interfaccia nuova; il contratto resta
byte per byte uguale (`AssetFile`, `TaskFileInfo`, stessi `id`: sono gli `id` dei media).

- [ ] **Test** (in `tests/it/media.rs` o nei file d'area): il file di un bene caricato si legge
  dall'indirizzo di oggi; un `id` di file di un altro bene o di una cosa da fare →
  404 sia in lettura sia in cancellazione; il documento particolare resta cifrato due volte
  (`encrypted = true`) e la lettura scrive l'audit come oggi; il giustificativo della spesa
  sostituito lascia un file; togliere la cosa da fare toglie i suoi media.
- [ ] Implementare; tutti i test verdi, contratto invariato; commit
  `refactor: gli allegati di documenti, beni, spese e cose da fare in media`.

### Task 3: Avatar dei progetti nell'API

**Files:** `database/migrations/0008_organi_e_staff.rs` (`project.color text null` con
`project_color_check`, `project.icon text null`), `src/models/project.rs`; nuovi
`src/actions/project_avatar.rs` (`ICONS`, `check_color`, `check_icon`) e
`src/http/handlers/project_images.rs`; `src/http/handlers/projects.rs`; `src/routes/api.rs`;
`tests/it/progetti.rs`

**Interfaces — Consumes:** `media::{add, first, delete, serve_image, url}`,
`Collection::ProjectAvatar`. **Produces:**
- `pub const ICONS: &[&str]` — circa 40 nomi Lucide in kebab-case, fra cui almeno `music`,
  `drum`, `guitar`, `piano`, `mic`, `trophy`, `dumbbell`, `bike`, `volleyball`, `calendar`,
  `megaphone`, `tent`, `book-open`, `graduation-cap`, `heart`, `users`, `star`, `flag`,
  `camera`, `palette`, `utensils`, `bus`, `map`, `church`, `tree-pine`, `sun`, `gift`,
  `ticket`, `wrench`, `hammer`, `briefcase`, `clipboard-list`, `euro`, `handshake`,
  `lightbulb`, `rocket`, `shield`, `sparkles`, `theater`, `party-popper`; ognuno deve esistere
  in `web/node_modules/@lucide/svelte/dist/icons/<nome>.svelte`.
- `ProjectSummary` e `ProjectDetail` con `color`, `icon`, `image_url: Option<String>`;
  `ProjectInput` e `ProjectUpdateInput` con `color`, `icon` (null li toglie).
- `PUT`/`DELETE`/`GET /projects/{project}/image` (`project_images.update|destroy|show`),
  binding del modello `Project`; 204, 204, il file (404 se non c'è).

- [ ] **Test**: crea con colore e icona, li rilegge in elenco e dettaglio; `#FFF` → 400
  `project.color_invalid`; `nope` → 400 `project.icon_invalid`; carica un PNG → `image_url`
  presente, `GET` dà gli stessi byte e la cache immutabile; ricaricato → `image_url` cambia e
  resta un file; `DELETE` → nullo e file tolto; senza `project.manage` → 403; progetto che non
  c'è → 404. Unitari: `check_color` (`#1a2b3c` sì; `#1A2B3C`, `red`, `#123` no).
- [ ] Implementare, contratto e `gen:api`, test; commit `feat: avatar dei progetti`.

### Task 4: Foto di persone e organizzazioni, dalla segreteria e dal portale

**Files:** nuovi `src/http/handlers/person_photos.rs`, `organization_photos.rs`,
`portal_person_photos.rs`; `src/http/handlers/persons.rs` (`Person`, `PersonRow`),
`organizations.rs`, `portal_people.rs`, `portal_family.rs`; `src/routes/api.rs`;
`tests/it/persone.rs`, `tests/it/contatti.rs`, `tests/it/portale.rs`

**Produces:** `photo_url` in `Person`, `PersonRow`, `Organization` e nelle persone di
`/portal/family` e `/portal/people/{person}` (lì con l'indirizzo del portale);
`PUT`/`DELETE`/`GET /persons/{person}/photo`, `/organizations/{organization}/photo`,
`/portal/people/{person}/photo` (`person_photos.*`, `organization_photos.*`,
`portal_person_photos.*`). Negli elenchi in SQL l'`id` della foto con una sottoquery su `media`,
non una query per riga.

- [ ] **Test**: carica, legge `photo_url` in scheda ed elenco, scarica, sostituisce (un file),
  toglie; senza `person.write` → 403; persona dell'altro ente → 404; dal portale il genitore
  carica la foto del figlio e la propria, la segreteria la vede; una persona di un'altra
  famiglia → 404 per `PUT` e `GET`.
- [ ] Implementare, contratto e `gen:api`, test; commit `feat: foto di persone e organizzazioni`.

### Task 5: Privacy: export GDPR, anonimizzazione, fusione

**Files:** `src/actions/gdpr.rs`, `src/http/handlers/merges.rs`, `tests/it/gdpr_persona.rs`,
`tests/it/fusione.rs`

- [ ] **Test**: l'export GDPR ha `photo` come data URL (`data:image/png;base64,…`) o null;
  l'anonimizzazione toglie foto e file dei documenti (righe e file); nella fusione la persona
  tenuta senza foto ne prende una copia (`media::copy`), con la foto non cambia; dopo
  l'annullamento ognuna ha il suo file e nessun percorso è condiviso.
- [ ] Implementare, test; commit `feat: foto nell'export GDPR, nell'anonimizzazione e nella fusione`.

### Task 6: Web — avatar dei progetti

**Files:** nuovi `web/src/lib/components/app/square-image-input.svelte` (scelta del file,
ritaglio al centro e riduzione a 512×512 con un canvas, `image/webp` con ricaduta su
`image/jpeg`, invio come `application/octet-stream`), `project-avatar.svelte` (immagine >
icona sul colore > iniziale sul colore; colore dal nome con un hash su una tavolozza leggibile
con testo bianco), `icon-picker.svelte` e `web/src/lib/project-icons.ts` (le stesse `ICONS`);
`web/src/routes/(app)/progetti/+page.svelte` (scheda), `[id]/+page.svelte` (intestazione),
`[id]/project-settings-sheet.svelte` (colore con `<input type="color">`, icona, immagine con
togli); testi in `web/messages/*.json`.

- [ ] `npm --prefix web run check` pulito; prova nel browser su `esempio-*`: colore, icona,
  immagine da un file grande non quadrato, tolta; screenshot. Commit `feat: avatar dei progetti nel web`.

### Task 7: Web — foto di persone e organizzazioni

**Files:** nuovo `web/src/lib/components/app/person-avatar.svelte` (foto o iniziali); scheda ed
elenco persone (`web/src/routes/(app)/persone/…`), scheda ed elenco organizzazioni, portale
(`web/src/routes/portale/…`); caricamento con `square-image-input.svelte` dove si può scrivere.

- [ ] `npm --prefix web run check`; prova nel browser su `esempio-*`, anche dal portale;
  screenshot. Commit `feat: foto profilo nel web`.

### Task 8: Diario e database di sviluppo

- [ ] `docs/migrazione-laravel.md`: una voce su `media` (collezioni, trigger al posto delle FK,
  lavoro notturno, formato 3, perché non `brand_asset`).
- [ ] `ops/dev-db-media.sql`, in una transazione e idempotente: crea `media` con vincoli, indici,
  RLS (`tenant_isolation`, FORCE) e trigger come le migrazioni; copia le righe delle quattro
  tabelle (stessi `id`, `path`, `size_bytes`, `sha256` dove c'erano, `custom_properties` `{}`; `expense_attachment` non
  ha `id`: uno nuovo, dimensione e impronta nulle) togliendo FORCE e audit attorno alle
  scritture come da memoria «migrazioni con dati e FORCE RLS»; poi via le quattro tabelle;
  aggiunge `project.color`, `project.icon` e il vincolo. Prova su una copia di `gestionale`,
  confronto con `ops/schema-dump.sh`; su `gestionale` solo con backup e ok di Luca.
- [ ] Commit `docs: diario e script per media, avatar e foto`.

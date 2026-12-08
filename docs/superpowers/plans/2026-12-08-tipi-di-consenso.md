# Tipi di consenso definiti dall'ente — piano di implementazione

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** ogni ente può aggiungere tipi di consenso oltre ai cinque fissi, rinominarli, renderli
obbligatori per l'iscrizione dal portale e archiviarli, con la gestione dei consensi di oggi.

**Architecture:** i cinque tipi di sempre restano una costante nel codice; la tabella
`consent_kind` tiene solo i tipi aggiunti e le modifiche ai cinque. L'elenco effettivo
(`consent_kinds::all`) li unisce, e lo usano le informative, la scheda della persona, il portale
e l'esportazione della configurazione.

**Tech Stack:** Laravel Rust 0.1.4, PostgreSQL 18 con FORCE RLS, utoipa, SvelteKit + shadcn-svelte, paraglide.

**Spec:** `docs/superpowers/specs/2026-12-08-tipi-di-consenso-design.md`

## Global Constraints

- Regole di `AGENTS.md`: query solo dentro la transazione dell'ente (mai filtri a mano su `tenant_id`, mai la connessione `owner` per i dati); corpo con `crate::http::Valid<T>`; errori `{"error": {"code", "detail"}}`.
- Contratto: dopo ogni task che lo cambia, `ops/cargo.sh run -q -- openapi > web/src/lib/api/openapi.json` e `npm --prefix web run gen:api`; a fine task il contratto generato coincide byte per byte con il file.
- I cinque tipi di sempre, in quest'ordine, con l'obbligatorietà di partenza: `privacy` (sì), `images` (no), `regulation` (sì), `marketing` (no), `code_of_conduct` (no).
- Un ente senza righe in `consent_kind` si comporta esattamente come oggi.
- I tipi non si cancellano. Il codice non cambia mai; il nome sì.
- Codici d'errore nuovi: `consent_kind.invalid` (400), `consent_kind.code_taken` (409).
- Permessi: lettura `person.read`, scrittura `structure.manage` (quelli di `NoticePolicy::view_any` e `NoticePolicy::create`).
- Il nome si salva nella lingua predefinita dell'ente con `custom_fields::i18n`.
- Commenti e commit in italiano, commit convenzionali, che finiscono con `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Il database di sviluppo `gestionale` non si tocca: lo script del Task 5 si prova solo su database di prova.
- Test: `ENV_FILE=.env.testing ops/cargo.sh test --test it <filtro>`; a fine task anche `ops/cargo.sh clippy --all-targets -- -D warnings` e `ops/cargo.sh fmt`.

## Review Focus

1. Tipo archiviato con un'informativa ancora in bozza: la bozza non si può più salvare né pubblicare con quel tipo (`notice.invalid`), ma quelle già pubblicate restano in vigore. Test nel Task 2.
2. `PUT` su un tipo di sempre con nome vuoto: il nome torna alla traduzione (`name` assente), non diventa una stringa vuota. Test nel Task 1.
3. Due enti: un tipo aggiunto dall'ente A non compare nell'elenco dell'ente B né si può usare per le sue informative. Test nei Task 1 e 2.
4. Tipo obbligatorio senza informativa pubblicata per l'entità dell'offerta: l'iscrizione dal portale passa. Test nel Task 3.
5. Codice con maiuscole o spazi in `POST` (`"Giornali Locali"`): `consent_kind.invalid`, non un 500. Test nel Task 1.

---

### Task 1: Tabella, elenco effettivo e API dei tipi

**Files:**
- Modify: `database/migrations/0010_comunicazioni_e_dati.rs` (tabella `consent_kind` prima di `notice`)
- Create: `src/actions/consent_kinds.rs`
- Modify: `src/actions/mod.rs`
- Create: `src/http/handlers/consent_kinds.rs`
- Modify: `src/http/handlers/mod.rs`, `src/routes/api.rs` (accanto alle rotte di `notices`)
- Modify: `src/error.rs` (`ConsentKindInvalid`, `ConsentKindCodeTaken`)
- Modify: `src/config_io.rs` (sezione `consent_kinds` prima di `notices`; `"consent_kind"` in `TABLES`)
- Create: `tests/it/tipi_consenso.rs`; Modify: `tests/it/main.rs`, `tests/it/configurazione.rs`
- Modify: `web/src/lib/api/openapi.json`, `web/src/lib/api/schema.d.ts` (rigenerati)

**Interfaces:**
- Produces, in `src/actions/consent_kinds.rs`:
  - `pub const BUILTIN: [(&str, bool); 5]` — codice e obbligatorietà di partenza, nell'ordine dei Global Constraints.
  - `pub fn is_builtin(code: &str) -> bool`
  - `#[derive(Serialize, utoipa::ToSchema)] pub struct ConsentKind { pub code: String, pub name: Option<String>, pub required: bool, pub archived: bool, pub builtin: bool }` — `name` assente = tipo di sempre non rinominato.
  - `pub async fn all(locale: &str) -> Result<Vec<ConsentKind>, AppError>` — i cinque nell'ordine di `BUILTIN` con la loro riga sovrapposta se c'è, poi i tipi dell'ente per `created_at`. Il nome è `coalesce(name_i18n ->> $locale, primo valore di name_i18n)`.
- Produces, rotte: `GET /consent-kinds` → `Vec<ConsentKind>`; `POST /consent-kinds` con `ConsentKindInput { code: String, name: String, required: bool }` → 201 `ConsentKind`; `PUT /consent-kinds/{code}` con `ConsentKindChange { name: Option<String>, required: bool, archived: bool }` → 204. Tag `persons`.

- [ ] **Step 1: Scrivi i test in `tests/it/tipi_consenso.rs`** (stile di `tests/it/consensi.rs`: `setup`, `login` come anna su `ctx.a`, `call`/`ok`)

  - `elenco_di_partenza`: `GET /api/consent-kinds` dà 5 voci con codici `["privacy","images","regulation","marketing","code_of_conduct"]`, `required` `[true,false,true,false,false]`, tutte `builtin: true`, `archived: false`, `name: null`.
  - `tipo_aggiunto_rinominato_archiviato`: `POST {"code":"giornali","name":"Foto sui giornali locali","required":true}` → 201; l'elenco ha 6 voci, l'ultima `{"code":"giornali","name":"Foto sui giornali locali","required":true,"builtin":false,"archived":false}`; `PUT /api/consent-kinds/giornali {"name":"Foto sui giornali","required":false,"archived":true}` → 204 e l'elenco lo riflette; `PUT /api/consent-kinds/inesistente` → 404.
  - `tipi_di_sempre_modificabili`: `PUT /api/consent-kinds/regulation {"name":"Regolamento interno","required":false,"archived":false}` → 204, poi `name` = `"Regolamento interno"`, `required: false`, `builtin: true`; `PUT` di nuovo con `"name": ""` → `name: null` (Review Focus 2).
  - `codici_rifiutati`: `POST` con codice `"privacy"` → 409 `consent_kind.code_taken`; di nuovo `"giornali"` dopo averlo creato → 409 `consent_kind.code_taken`; codice `"Giornali Locali"` → 400 `consent_kind.invalid` (Review Focus 5); nome `"  "` → 400 `consent_kind.invalid`; `PUT` su un tipo aggiunto con `"name": ""` → 400 `consent_kind.invalid`.
  - `tipi_separati_per_ente`: anna crea `giornali` su `ctx.a`; bruno (`ctx.b`, `"bruno@example.org"`, `"password-di-b"`) vede solo i 5 di partenza (Review Focus 3).
  - in `tests/it/configurazione.rs::esporta_importa_identico`, nell'ente A prima dell'esportazione: `POST /api/consent-kinds {"code":"giornali","name":"Foto sui giornali locali","required":true}` e `PUT /api/consent-kinds/images {"name":"Foto e video","required":true,"archived":false}`; dopo l'importazione in B, `GET /api/consent-kinds` di B contiene `giornali` con quel nome e `required: true`, e `images` con nome `"Foto e video"`.
  - `audit_dei_tipi`: dopo il `POST`, `audit_log` dell'ente A ha una riga `action = 'create'`, `entity = 'consent_kind'` (leggila con `tenancy::run` come fa `tests/it/audit_eventi.rs`).

- [ ] **Step 2: Esegui i test e verifica che falliscano**

  Run: `ENV_FILE=.env.testing ops/cargo.sh test --test it tipi_consenso configurazione`
  Expected: FAIL, 404 su `/api/consent-kinds`.

- [ ] **Step 3: Aggiungi la tabella `consent_kind` in `0010`**, prima di `notice`, con il builder e la funzione `ente`:
  `tenant_id`, `id uuid default uuidv7()`, `code text`, `name_i18n jsonb null`, `required boolean`, `archived_at timestamp null`, `created_at timestamp default adesso()`; `primary(["tenant_id","id"])`; `unique(["tenant_id","code"])` con nome `consent_kind_tenant_id_code_key`; check `consent_kind_code_check` = `code ~ '^[a-z0-9][a-z0-9_-]*$'`; check `consent_kind_name_i18n_check` = `name_i18n is null or i18n_ok(name_i18n)`; check `consent_kind_name_check` = `name_i18n is not null or code in ('privacy', 'images', 'regulation', 'marketing', 'code_of_conduct')`.
  RLS, policy, grant e trigger `audit` arrivano da sé con `0011`, che li applica a ogni tabella con `tenant_id`: non aggiungere nulla lì.
  Togli il check `notice_kind_check` dalla tabella `notice`.

- [ ] **Step 4: Implementa `src/actions/consent_kinds.rs`** (interfacce sopra) e gli handler `index`, `store`, `update` in `src/http/handlers/consent_kinds.rs`, con le query in `crate::sql` e un commento `// SQL:` come nel resto del codice.
  - `store`: `valid_code` di `custom_fields`, con `CodeInvalid` portato a `ConsentKindInvalid`; nome vuoto → `ConsentKindInvalid`; `is_builtin` o violazione d'unicità → `ConsentKindCodeTaken`.
  - `update`: per un tipo di sempre fa insert o update della riga (`on conflict (tenant_id, code)`); per un altro codice aggiorna la riga o dà `NotFound`. Nome vuoto o assente: `null` per un tipo di sempre, `ConsentKindInvalid` per gli altri. `archived_at` è `adesso` se `archived` e prima era nullo, resta com'era se era già archiviato, `null` se `!archived`.
  - Autorizzazione con `NoticePolicy::view_any` (`index`) e `NoticePolicy::create` (`store`, `update`).
  - Errori in `src/error.rs`: `ConsentKindInvalid` → `"consent_kind.invalid"` (400), `ConsentKindCodeTaken` → `"consent_kind.code_taken"` (409).
  - In `src/config_io.rs` la sezione `consent_kinds` con `Kind::Plain(plain("consent_kind", &["name_i18n", "required", "archived_at"]))` subito prima di `notices`, e `"consent_kind"` in `TABLES`. Una riga di un tipo non di sempre senza nome la rifiuta il check `consent_kind_name_check`.

- [ ] **Step 5: Esegui i test e verifica che passino**

  Run: `ENV_FILE=.env.testing ops/cargo.sh test --test it tipi_consenso configurazione`, poi tutta la suite (`ENV_FILE=.env.testing ops/cargo.sh test`)
  Expected: PASS.

- [ ] **Step 6: Rigenera il contratto, poi clippy e fmt**

  Run: `ops/cargo.sh run -q -- openapi > web/src/lib/api/openapi.json && npm --prefix web run gen:api && npm --prefix web run check`
  Expected: nessun errore.

- [ ] **Step 7: Commit** — `feat: tipi di consenso definiti dall'ente`

### Task 2: Le informative e la scheda della persona usano l'elenco

**Files:**
- Modify: `src/actions/consents.rs` (togli `KINDS`; `check_notice` asincrona; commento del campo `kind`)
- Modify: `src/http/handlers/notices.rs` (await di `check_notice`)
- Modify: `src/http/handlers/person_consents.rs` (`index`)
- Modify: `tests/it/tipi_consenso.rs`

**Interfaces:**
- Consumes: `consent_kinds::all`.
- Produces: `pub(crate) async fn check_notice(n: &NoticeInput) -> Result<(), AppError>` — `NoticeInvalid` se il tipo non è nell'elenco effettivo o è archiviato, oltre ai controlli di oggi. Il commento di `Notice::kind` diventa `/// Codice del tipo di consenso (`GET /consent-kinds`).`

- [ ] **Step 1: Aggiungi i test**
  - `informative_dei_tipi`: un'informativa di tipo `giornali` si crea (200); di tipo `"inesistente"` → 400 `notice.invalid`; con `giornali` archiviato, `POST` di un'informativa nuova → 400 `notice.invalid` e `PUT` di una bozza `giornali` già esistente → 400 `notice.invalid` (Review Focus 1); l'informativa `giornali` pubblicata prima dell'archiviazione resta con `retired_at: null` in `GET /api/notices`; nell'ente B (bruno), un'informativa di tipo `giornali` → 400 `notice.invalid`.
  - `scheda_con_tipo_archiviato`: due persone, informativa `giornali` pubblicata; `POST /api/persons/{p1}/consents` per p1 (corpo come in `tests/it/consensi.rs`); archivia `giornali`; `GET /api/persons/{p1}/consents` contiene `kind: "giornali"` con lo storico; `GET /api/persons/{p2}/consents` non contiene `giornali`.

- [ ] **Step 2: Esegui e verifica che falliscano**

  Run: `ENV_FILE=.env.testing ops/cargo.sh test --test it tipi_consenso`
  Expected: FAIL: oggi `"giornali"` è rifiutato da `KINDS`.

- [ ] **Step 3: Implementa.** `check_notice` usa `consent_kinds::all` con la lingua predefinita dell'ente (o `"it"` nell'importazione, dove la lingua non serve). In `person_consents::index` scarta le voci di un tipo archiviato che hanno `history` vuota.

- [ ] **Step 4: Esegui i test** (`tipi_consenso`, `consensi`, `configurazione`) e verifica che passino.

- [ ] **Step 5: Contratto (cambia il commento di `kind`), clippy, fmt, commit** — `feat: informative e consensi con i tipi dell'ente`

### Task 3: Portale, obbligatori e archiviati

**Files:**
- Modify: `src/actions/portal.rs` (`offer_notices`)
- Modify: `src/http/handlers/portal_offer_notices.rs`
- Modify: `src/http/handlers/portal_enrollments.rs` (togli `REQUIRED_NOTICES`)
- Modify: `tests/it/tipi_consenso.rs`

**Interfaces:**
- Consumes: `consent_kinds::all`, `consents::Notice`.
- Produces, in `src/actions/portal.rs`:
  - `#[derive(Serialize, utoipa::ToSchema)] pub struct OfferNotice { #[serde(flatten)] pub notice: Notice, /// Va accettata per iscriversi. pub required: bool }`
  - `pub async fn offer_notices(offer: Uuid, locale: &str) -> Result<Vec<OfferNotice>, AppError>` — senza le informative dei tipi archiviati; `required` dall'elenco effettivo.
- `GET /portal/offers/{offer}/notices` risponde `Vec<OfferNotice>`. Il commento dell'handler diventa: «Informative da leggere per iscriversi a un'offerta: quelle dei tipi obbligatori da accettare, le altre a scelta. Basta l'accesso.»

- [ ] **Step 1: Aggiungi i test**, ricalcando il percorso del portale di `tests/it/portale.rs::la_famiglia_nel_portale` (account del genitore, figlio, offerta, entità con `section_entity`):
  - `portale_con_tipi_dell_ente`: informative pubblicate `privacy` e `giornali` (obbligatorio) per l'entità dell'offerta. `GET /api/portal/offers/{o}/notices` dà due voci, entrambe `required: true`. Iscrizione con la sola privacy accettata → 400 `enrollment.choices_invalid`; con entrambe → 201.
  - `obbligatorio_reso_facoltativo`: `PUT /api/consent-kinds/privacy {"required": false, "archived": false}`; iscrizione senza consensi → 201.
  - `obbligatorio_senza_informativa`: tipo `giornali` obbligatorio, nessuna informativa pubblicata; iscrizione con la sola privacy accettata → 201 (Review Focus 4).
  - `archiviato_fuori_dal_portale`: `giornali` pubblicato e poi archiviato. Non compare in `GET /api/portal/offers/{o}/notices` e non blocca l'iscrizione.

- [ ] **Step 2: Esegui e verifica che falliscano**

  Run: `ENV_FILE=.env.testing ops/cargo.sh test --test it tipi_consenso`
  Expected: FAIL (manca `required`; `giornali` non blocca).

- [ ] **Step 3: Implementa** `OfferNotice` e `offer_notices` come da interfacce; in `portal_enrollments::store` gli obbligatori sono le voci con `required`.

- [ ] **Step 4: Esegui** `tipi_consenso` e `portale`: PASS.

- [ ] **Step 5: Contratto, clippy, fmt, commit** — `feat: portale con i tipi di consenso dell'ente`

### Task 4: Web

**Files:**
- Modify: `web/src/lib/notices.ts`
- Create: `web/src/routes/(app)/impostazioni/informative/kinds-card.svelte`
- Modify: `web/src/routes/(app)/impostazioni/informative/+page.ts`, `+page.svelte`
- Modify: `web/src/routes/(app)/persone/[id]/+page.ts`, `consents-card.svelte`
- Modify: `web/src/routes/portale/iscrizione/+page.svelte`
- Modify: `web/messages/it.json`, `en.json`, `de.json`

**Interfaces:**
- Consumes: `Schemas['ConsentKind']`, `Schemas['OfferNotice']`, le rotte dei Task 1 e 3.
- Produces: `export function kindName(kinds: Schemas['ConsentKind'][], code: string): string` in `notices.ts`: nome dell'ente, altrimenti `noticeKinds[code]()`, altrimenti il codice.

- [ ] **Step 1: Impostazioni → Informative.** `+page.ts` carica anche `/consent-kinds`. In cima alla pagina, `kinds-card.svelte`:
  - una riga per tipo con il nome (`kindName`), un badge «Obbligatorio» se `required` e un badge «Archiviato» se `archived` (la riga archiviata con `opacity-60` come le informative ritirate);
  - un bottone matita per riga che apre un `FormDialog` con nome, «Obbligatorio per iscriversi» e «Archiviato» (per un tipo di sempre il nome può restare vuoto: torna quello standard);
  - un bottone «Nuovo tipo» con nome e obbligatorio, e codice `slug(name).replaceAll('-', '_')`;
  - dopo il salvataggio `invalidateAll()`; gli errori con `ErrorAlert`, come nella pagina.

  I gruppi delle informative seguono l'ordine dell'elenco e usano `kindName` nel titolo. La scelta del tipo nel modulo dell'informativa elenca solo i tipi non archiviati.

- [ ] **Step 2: Scheda della persona.** `+page.ts` carica anche `/consent-kinds`; `consents-card.svelte` riceve `kinds` e mostra `kindName(kinds, c.kind)`.

- [ ] **Step 3: Portale.** In `iscrizione/+page.svelte` togli la costante `required`: usa `n.required`, e il tipo diventa `Schemas['OfferNotice']`.

- [ ] **Step 4: Traduzioni** in `it.json`, con equivalenti in `en.json` e `de.json`:
  - `consent_kinds_title`: «Tipi di consenso»
  - `consent_kinds_new`: «Nuovo tipo»
  - `consent_kinds_name`: «Nome»
  - `consent_kinds_name_hint`: «Vuoto: il nome standard»
  - `consent_kinds_required`: «Obbligatorio per iscriversi»
  - `consent_kinds_archived`: «Archiviato»
  - `consent_kinds_archived_hint`: «Non si chiede più nel portale; i consensi già dati restano»
  - `consent_kinds_edit`: «Modifica {name}»
  - `error_consent_kind_invalid`: «Nome o codice del tipo non validi.»
  - `error_consent_kind_code_taken`: «Esiste già un tipo con questo nome.»

- [ ] **Step 5: Verifica**

  Run: `npm --prefix web run check` e `npm --prefix web run lint` (se lo script c'è).
  Expected: nessun errore.

  Nel browser, solo su un ente `esempio-*` (`ops/dev.sh` già avviato su un database con gli enti d'esempio, mai su `gestionale`), accedi con «Accedi con Sviluppo»:
  - crea un tipo, poi un'informativa di quel tipo, e pubblicala;
  - controlla che il portale la chieda;
  - archivia il tipo e controlla che il portale non la chieda più.

  Allega le schermate al rapporto.

- [ ] **Step 6: Commit** — `feat: tipi di consenso nel web`

### Task 5: Allineamento del database di sviluppo e documentazione

**Files:**
- Create: `ops/dev-db-consent-kinds.sql`
- Modify: `AGENTS.md` (elenco degli script `ops/dev-db-*.sql`), `docs/migrazione-laravel.md` (una voce di diario)

- [ ] **Step 1: Scrivi lo script**, sul modello di `ops/dev-db-media.sql`: intestazione con scopo, uso (solo con l'ok dell'utente, dopo un backup e una prova su una copia) e cosa cambia; una sola transazione; rieseguibile.
  - Crea `consent_kind` se manca, identica a `0010`.
  - Abilita RLS e FORCE, ricrea la policy `tenant_isolation` come in `0011`.
  - Ricrea il trigger `audit` e dà i permessi ad `app_user` come in `0011`.
  - `alter table notice drop constraint if exists notice_kind_check`.

- [ ] **Step 2: Verifica lo script su database di prova.**
  - Con il codice di `main` (una worktree al commit base), costruisci lo schema con `ops/schema-dump.sh`, che crea `gestionale_schema`.
  - Applicaci lo script due volte, come `app_owner`, con `ON_ERROR_STOP=1`.
  - Scarica lo schema con lo stesso filtro di `ops/schema-dump.sh` e confrontalo con l'uscita di `ops/schema-dump.sh` di questo branch.

  Expected: nessuna differenza, salvo l'ordine documentato nell'intestazione dello script. Mai su `gestionale`.

- [ ] **Step 3: Commit** — `docs: script e diario dei tipi di consenso`

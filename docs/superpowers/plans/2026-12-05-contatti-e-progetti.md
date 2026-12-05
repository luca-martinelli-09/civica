# Contatti, storico e progetti — piano di sviluppo

> **Per chi esegue:** SOTTO-SKILL OBBLIGATORIA: superpowers:subagent-driven-development (consigliata) o superpowers:executing-plans, un task alla volta. I passi usano le caselle (`- [ ]`).

**Obiettivo:** contatti nell'anagrafica unica (punti di contatto, relazioni anche fra organizzazioni con ruolo, storico dei contatti) e progetti con cose da fare (stati per progetto, più assegnati, allegati, @contatti, "Le mie cose da fare"); via il passaggio di consegne delle cariche.

**Architettura:** tabelle nuove accanto a `person`/`organization` nella migrazione `0003`, la tabella `task` rifatta con progetti e stati nella `0008`; RLS e audit li applica la `0011` già esistente. Handler per risorsa in `src/http/handlers/`, logica condivisa in `src/actions/contacts.rs` e `src/actions/tasks.rs`, pagine SvelteKit in `web/`.

**Stack:** Laravel Rust 0.1.4, PostgreSQL con FORCE RLS, utoipa (contratto OpenAPI), SvelteKit + shadcn-svelte, paraglide (i18n).

**Spec:** `docs/superpowers/specs/2026-12-05-contatti-e-progetti-design.md` — leggerlo prima di ogni task: il piano dice *dove* e *con che nomi*, lo spec dice *cosa* e *perché*.

## Vincoli globali

- Prima di toccare il codice leggere `AGENTS.md` e, per l'area, `docs/migrazione-laravel.md`; per le API del framework la skill `writing-laravel-rust-apps` (mai a memoria).
- Corpi solo con `crate::http::Valid<T>`, query solo con `crate::http::Query<T>`; errori di dominio con `AppError` nel formato `{"error": {"code", "detail"}}`; codici d'errore in `snake.case` con prefisso dell'area (`contact.*`, `project.*`, `task.*`).
- Ogni task che cambia il contratto finisce con: `ops/cargo.sh run -q -- openapi > web/src/lib/api/openapi.json` e `npm --prefix web run gen:api`; il test del contratto deve passare.
- Migrazioni corrette **sul posto** (niente migrazioni nuove): tabelle con `tenant_id uuid not null default app_tenant() references platform.tenant (id)`, `id uuid not null default uuidv7()`, chiave `(tenant_id, id)`, chiavi esterne composte `(tenant_id, …)`.
- DB di sviluppo `gestionale` con dati veri di `banda-sona`: **non si ricrea**. Ogni cambio di schema si applica a mano con psql come `postgres` e si riallinea l'impronta: `update _sqlx_migrations set checksum = decode('<sha384sum del file>','hex') where version = N`. Prove nel browser solo sugli enti `esempio-*`.
- Commenti, messaggi d'errore per l'utente, commit in italiano; commit convenzionali (`feat:`, `fix:`, `refactor:`…), con `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
- Ogni etichetta nuova del web va in `web/messages/it.json`, `en.json`, `de.json` (`npm --prefix web run check:i18n` passa).
- Verifiche a ogni task backend: `ENV_FILE=.env.testing ops/cargo.sh test --test it <area>`, `ops/cargo.sh clippy --all-targets -- -D warnings`, `ops/cargo.sh fmt`.

## Punti da controllare in revisione

1. **Stato tolto mentre è in uso:** togliere "In attesa" da un progetto con 3 cose in quello stato senza dire dove spostarle → 400 `project.status_in_use`, niente perso; con lo spostamento indicato → le 3 cose nel nuovo stato. (Task 7)
2. **Chi è assegnato ma non ha `project.read`:** apre la sua cosa da fare e la modifica; il progetto e le altre cose da fare gli rispondono 403; tolto dagli assegnati, perde l'accesso subito. (Task 8)
3. **Progetto archiviato:** non accetta cose da fare nuove né spostamenti (400 `project.archived`), ma resta leggibile. (Task 8)
4. **Ordine nelle colonne:** spostare la cosa in posizione 0 di una colonna con 5 cose la mette in cima e rinumera le altre senza buchi né doppioni. (Task 8)
5. **Persona citata e poi anonimizzata o fusa:** il testo `@Nome Cognome` diventa il nome anonimo; dopo una fusione la cosa da fare cita la persona tenuta, una volta sola. (Task 9)

---

### Task 1: Schema dei contatti

**Files:**
- Modify: `database/migrations/0003_persone.sql` (dopo `person_relation`, riga ~212)
- Modify: `database/migrations/0011_isolamento_e_audit.sql` (lista `reach` ~riga 186, `audit_forget_person` ~riga 150)
- Test: `tests/it/contatti.rs` (nuovo, registrato in `tests/it/main.rs`)

**Interfaces:**
- Produce le tabelle:
  - `contact_point(tenant_id, id, person_id uuid null, organization_id uuid null, kind text, value text, label text null, position int not null default 0)` con `check (num_nonnulls(person_id, organization_id) = 1)`, `check (kind in ('email','phone','pec','website','social','other'))`, `check (length(trim(value)) > 0)`; FK `on delete cascade` verso persona e organizzazione; indici `(tenant_id, person_id)` e `(tenant_id, organization_id)`.
  - `person_relation.role text` (facoltativa).
  - `relation_type.source text not null default 'person' check (source in ('person','organization'))`.
  - `organization_relation(tenant_id, id, relation_type_id, organization_id, related_organization_id, role text null, valid_from date not null default current_date, valid_to date null, note text null)` con `check (organization_id <> related_organization_id)`, `check (valid_to is null or valid_to >= valid_from)`.
  - `contact_log(tenant_id, id, contacted_on date not null default current_date, by_person_id uuid null, channel text not null, subject text not null check (length(trim(subject)) > 0), outcome text null, task_id uuid null, created_by_account_id uuid null, created_at timestamptz not null default now())`. La FK verso `task` si aggiunge nel Task 2 (`alter table contact_log add foreign key … on delete set null`), perché `task` è nella `0008`.
  - `contact_log_party(tenant_id, id, contact_log_id, person_id null, organization_id null)` con `num_nonnulls = 1`, `on delete cascade` dal log, unici parziali `(tenant_id, contact_log_id, person_id)` e `(tenant_id, contact_log_id, organization_id)`.
- In `0011`: `('contact_point', 'person_id')` e `('contact_log_party', 'person_id')` nella lista `reach` (con `person_id` vuoto `app_visible` è vero, quindi le righe delle organizzazioni restano visibili); `'contact_point', 'contact_log_party'` nella lista di `audit_forget_person` e `contact_log` con la condizione su `by_person_id`.

- [ ] **Passo 1: test che fallisce** — in `tests/it/contatti.rs`, `#[laravel::test] async fn schema_dei_contatti_isolato(app)`: con `setup`, dentro `begin(&ctx.pool, tenant_a)` inserisce una persona e un `contact_point` (`kind 'email'`); dentro la transazione dell'ente B `select count(*) from contact_point` vale `0`; un `insert` con `person_id` e `organization_id` entrambi vuoti fallisce col vincolo.
- [ ] **Passo 2:** `ENV_FILE=.env.testing ops/cargo.sh test --test it contatti` → FALLISCE (`relation "contact_point" does not exist`).
- [ ] **Passo 3:** scrivere le tabelle e le righe di `0011` sopra.
- [ ] **Passo 4:** il test passa; passa anche `ENV_FILE=.env.testing ops/cargo.sh test --test it isolamento` (le policy coprono le tabelle nuove).
- [ ] **Passo 5:** applicare al DB di sviluppo con psql (le sole istruzioni nuove, più `enable/force row level security`, `create policy tenant_isolation`, `create policy reach`, il trigger `audit` come nel ciclo della `0011`, e la nuova `audit_forget_person` con `create or replace`) e riallineare le impronte di 0003 e 0011. Verifica: `ops/cargo.sh run -- migrate --force --database owner` non segnala cambi.
- [ ] **Passo 6: commit** `feat: schema dei contatti (punti di contatto, relazioni fra organizzazioni, storico)`

### Task 2: Schema dei progetti e via il passaggio di consegne

**Files:**
- Modify: `database/migrations/0008_organi_e_staff.sql` (tabella `task`, riga 58)
- Modify: `database/migrations/0011_isolamento_e_audit.sql` (lista di `audit_forget_person`; `task_file` nell'elenco escluso dall'audit, come `asset_file`)
- Create: `src/models/project.rs`, `src/models/task.rs` (modelli `Project`, `TaskStatus`, `Task`, `TaskAssignee`, `TaskContact`, `TaskFile`); Modify: `src/models/mod.rs`, `src/models/body.rs` (togliere il `Task` alle righe 46-65)
- Delete: `src/http/handlers/office_tasks.rs`, `src/http/handlers/tasks.rs`; Modify: `src/http/handlers/mod.rs`, `src/routes/api.rs` (righe 213-214)
- Modify: `src/actions/governance.rs` (togliere `Task`, `tasks_of`), `src/http/handlers/offices.rs` (togliere `HANDOVER`, l'inserimento delle voci e la voce `invite`), `src/http/handlers/governance_warnings.rs`
- Modify: `web/src/routes/(app)/organi/warnings-card.svelte` e le pagine degli organi che chiamano `/offices/{id}/tasks` o `/tasks/{id}/done`
- Test: `tests/it/organi.rs`

**Interfaces:**
- Tabelle:
  - `project(tenant_id, id, name text not null check (length(trim(name)) > 0), description text null, archived_at timestamptz null, created_at timestamptz not null default now(), created_by_account_id uuid null)`.
  - `task_status(tenant_id, id, project_id uuid null, name text not null, category text not null check (category in ('open','waiting','closed')), position int not null)`; unico `(tenant_id, coalesce(project_id, '00000000-0000-0000-0000-000000000000'), lower(name))`; `on delete cascade` dal progetto.
  - `task` rifatta: `(tenant_id, id, project_id uuid null, title text not null check (length(trim(title)) > 0), description text null, status_id uuid not null, due_on date null, position int not null default 0, closed_at timestamptz null, closed_by_person_id uuid null, created_at timestamptz not null default now(), created_by_account_id uuid null)`; FK `status_id` verso `task_status` (senza cascade), `project_id` verso `project` (`on delete cascade`).
  - `task_assignee(tenant_id, task_id, person_id)`, chiave `(tenant_id, task_id, person_id)`, cascade dalla cosa da fare.
  - `task_contact(tenant_id, id, task_id, person_id null, organization_id null)`, `num_nonnulls = 1`, unici parziali come `contact_log_party`.
  - `task_file`: come `asset_file` (`database/migrations/0009_inventario.sql:149`), con `task_id`.
  - `alter table contact_log add foreign key (tenant_id, task_id) references task (tenant_id, id) on delete set null (task_id)`.
- `governance_warnings::show` risponde con `people_to_invite: Vec<OfficeToInvite { office_id, person_id, person_name, role_label }>` al posto di `open_handovers`/`handovers`: le cariche in corso il cui ruolo concede ruoli (`option_item.attrs -> 'grants_roles'` non vuoto) e la cui persona non ha un account.

- [ ] **Passo 1: test che fallisce** — in `tests/it/organi.rs`, `avviso_invito_per_carica_che_concede_ruoli`: crea una carica con un ruolo che concede `segreteria` per una persona senza account; `GET /api/governance/warnings` ha `people_to_invite[0].person_id` uguale alla persona; `GET /api/offices/{id}/tasks` risponde 404 (rotta tolta). Aggiornare o togliere i test esistenti sulle consegne.
- [ ] **Passo 2:** il test fallisce.
- [ ] **Passo 3:** schema, modelli e rimozioni sopra; il nuovo avviso in `governance_warnings.rs`; la card del web mostra "Da invitare nel gestionale" con link alla scheda accessi della persona.
- [ ] **Passo 4:** `ops/cargo.sh test --test it organi` passa; contratto rigenerato; `npm --prefix web run check` passa.
- [ ] **Passo 5:** DB di sviluppo: `drop table task cascade` e creazione delle tabelle nuove con RLS, policy e audit; impronte di 0008 e 0011 riallineate.
- [ ] **Passo 6: commit** `refactor: via il passaggio di consegne, tabella task rifatta per i progetti`

### Task 3: Permessi e modulo dei progetti

**Files:**
- Modify: `src/permissions.rs` (costanti e `CATALOG`), `src/actions/tenant_modules.rs` (`MODULES` diventa `[&str; 14]` con `"projects"`), `profiles/{aps,banda,oratorio,sport}.yaml` (ruolo `segreteria`: `project.read`, `project.manage`)
- Modify: `web/src/lib/permissions.ts` (area "Progetti" in `AREAS`), `web/src/lib/modules.ts` (modulo `projects` con rotte `/(app)/progetti`, `/(app)/progetti/[id]`, `/(app)/cose-da-fare`), `web/messages/*.json`
- Test: `tests/it/ruoli.rs`, `tests/it/profili.rs`

**Interfaces:**
- `pub const PROJECT_READ: &str = "project.read";`, `pub const PROJECT_MANAGE: &str = "project.manage";` (non in `LIMITED`).
- Messaggi: `perm_project_read`, `perm_project_manage`, `perm_group_projects`, `nav_projects`, `nav_my_tasks`.

- [ ] **Passo 1: test che fallisce** — `ruoli.rs`: il catalogo dei permessi (`GET` già usato dai test dei ruoli) contiene `project.read` e `project.manage`; un ruolo con `reach = 'section'` e `project.read` è rifiutato con `role.reach_permission`. `profili.rs`: dopo l'applicazione del profilo `banda`, il ruolo `segreteria` ha `project.manage`.
- [ ] **Passo 2:** fallisce. **Passo 3:** implementare. **Passo 4:** passa; contratto e `check:i18n` a posto.
- [ ] **Passo 5: commit** `feat: permessi e modulo dei progetti`

### Task 4: Punti di contatto e scheda dell'organizzazione (API)

**Files:**
- Create: `src/models/contact_point.rs` (modello + `ContactPolicy`: `view_any` = `person.read`, `write` = `person.write`), `src/http/handlers/contact_points.rs`
- Modify: `src/http/handlers/organizations.rs` (aggiungere `show`), `src/routes/api.rs` (nuova funzione `contact_routes()` registrata dove sono le altre)
- Test: `tests/it/contatti.rs`

**Interfaces:**
- `GET /persons/{person}/contact-points`, `GET /organizations/{organization}/contact-points` → `Vec<ContactPoint { id, kind, value, label, position }>`, ordinati per `position`, `kind`.
- `POST /contact-points` con `ContactPointInput { person_id: Option<Uuid>, organization_id: Option<Uuid>, kind: String, value: String, label: Option<String> }` → `201 Saved`; `PUT /contact-points/{contact_point}` (stessi campi tranne il proprietario); `DELETE /contact-points/{contact_point}` → 204.
- `contacts::clean_value(kind: &str, raw: &str) -> Result<String, AppError>` in `src/actions/contacts.rs`: `email`/`pec` validi e in minuscolo (`contact.email_invalid`), `phone` con `persons::normalize_phone` (`contact.phone_invalid`), `website` con `http(s)://` aggiunto se manca (`contact.url_invalid`), `social`/`other` testo non vuoto; `kind` sconosciuto → `contact.kind_invalid`; proprietario mancante o doppio → `contact.owner_invalid`.
- `GET /organizations/{organization}` → `Organization` (lo struct già esistente).

- [ ] **Passo 1: test che falliscono** — `punti_di_contatto`: su una persona aggiunge `{"kind":"phone","value":"045 1234567","label":"ufficio"}` → la lista ha `value == "+390451234567"`; `{"kind":"email","value":"Mario@Example.org"}` → `"mario@example.org"`; `{"kind":"email","value":"x"}` → 400 `contact.email_invalid`; senza proprietario → 400 `contact.owner_invalid`; lo stesso su un'organizzazione; un account con solo `person.read` riceve 403 sul `POST`. `scheda_organizzazione`: `GET /api/organizations/{id}` restituisce `name`.
- [ ] **Passo 2:** fallisce. **Passo 3:** implementare. **Passo 4:** passa; contratto rigenerato.
- [ ] **Passo 5: commit** `feat: punti di contatto di persone e organizzazioni`

### Task 5: Relazioni fra organizzazioni e ruolo (API)

**Files:**
- Modify: `src/http/handlers/person_relations.rs` (campo `role` in `NewRelation`, nella risposta `PersonRelation` e nella query), `src/http/handlers/relation_types.rs` (campo `source` in input e risposta; `target = person` con `source = organization` rifiutato: `relation.source_invalid`), `src/config_io.rs:383` (aggiungere `"source"` alle colonne di `relation_type`)
- Create: `src/models/organization_relation.rs`, `src/http/handlers/organization_relations.rs`
- Test: `tests/it/relazioni.rs`, `tests/it/configurazione.rs`

**Interfaces:**
- `POST /person-relations` accetta `role: Option<String>`; `PersonRelation` espone `role`.
- `GET /organizations/{organization}/relations` → `Vec<OrganizationLink { id, type_name, direction: "outgoing"|"incoming", other_person_id: Option<Uuid>, other_organization_id: Option<Uuid>, other_name, role, valid_from, valid_to, note, active }>`: unisce le `person_relation` verso l'organizzazione (persone, direzione `incoming`) e le `organization_relation` nei due versi.
- `POST /organization-relations` con `{ relation_type_id, organization_id, related_organization_id, role?, valid_from?, note? }` (tipo con `source = organization` e `target = organization`, altrimenti `relation.target_mismatch`); `POST /organization-relations/{organization_relation}/end` come per le persone.

- [ ] **Passo 1: test che fallisce** — in `relazioni.rs`, `ruoli_e_relazioni_fra_organizzazioni`: tipo "incarico" (`source person`, `target organization`), relazione Bea Conti → Comune con `role "Assessore allo sport"`; `GET /api/organizations/{comune}/relations` ha una riga `other_name "Bea Conti"`, `role "Assessore allo sport"`; tipo "patrocina" (`source organization`, `target organization`) fra Comune e Pro Loco: compare nei due versi con `direction` opposta; con un tipo `source person` → 400 `relation.target_mismatch`. In `configurazione.rs`: l'esportazione della configurazione contiene `source` per i tipi di relazione.
- [ ] **Passo 2:** fallisce. **Passo 3:** implementare. **Passo 4:** passa; contratto rigenerato.
- [ ] **Passo 5: commit** `feat: relazioni fra organizzazioni e ruolo nelle relazioni`

### Task 6: Storico dei contatti (API e cronologia)

**Files:**
- Create: `src/models/contact_log.rs`, `src/http/handlers/contact_logs.rs`; Modify: `src/actions/contacts.rs` (`ensure_channels`), `src/http/handlers/timeline.rs`
- Test: `tests/it/contatti.rs`, `tests/it/cronologia.rs`

**Interfaces:**
- `contacts::ensure_channels(locale: &str) -> Result<(), AppError>`: crea al primo uso l'elenco `option_list` `contact_channels` con le voci `phone` Telefono, `email` Email, `in_person` Di persona, `message` Messaggio, `letter` Lettera, `social` Social, `other` Altro (stesso schema di `actions::governance::ensure_defaults`).
- `GET /contact-channels` → `Vec<{ code, label }>` (le voci attive).
- `GET /contact-logs?person_id=|organization_id=|task_id=` (uno solo, `contact.filter_invalid` altrimenti) → `Vec<ContactLog { id, contacted_on, by_person_id, by_name, channel, channel_label, subject, outcome, task_id, task_title, parties: Vec<Party { person_id, organization_id, name }> }>`, dal più recente.
- `POST /contact-logs` con `{ contacted_on?, by_person_id?, channel, subject, outcome?, task_id?, persons: Vec<Uuid>, organizations: Vec<Uuid> }` (almeno una parte: `contact.parties_required`; canale non nell'elenco: `contact.channel_invalid`; `by_person_id` predefinito la persona dell'account) → `201 Saved`; `PUT /contact-logs/{contact_log}`, `DELETE /contact-logs/{contact_log}`. Permesso: `person.write` (il Task 8 aggiunge chi lavora sulla cosa da fare indicata in `task_id`).
- `TimelineItem` riceve `contact: Option<TimelineContact { channel_label, subject, outcome }>`; nella cronologia della persona entra un ramo `union all` dalle `contact_log_party` della persona con `event_type = 'contact.logged'`.

- [ ] **Passo 1: test che fallisce** — `storico_dei_contatti`: registra un contatto con Bea e il Comune (`channel "phone"`, `subject "Patrocinio festa"`, `outcome "Richiamare a gennaio"`); `GET ?person_id=bea` e `GET ?organization_id=comune` lo restituiscono con 2 `parties`; senza parti → 400 `contact.parties_required`; `channel "fax"` → 400 `contact.channel_invalid`. In `cronologia.rs`: la cronologia di Bea ha una voce `event_type "contact.logged"` con `contact.subject "Patrocinio festa"`.
- [ ] **Passo 2:** fallisce. **Passo 3:** implementare. **Passo 4:** passa; contratto rigenerato.
- [ ] **Passo 5: commit** `feat: storico dei contatti, anche nella cronologia della persona`

### Task 7: Progetti e stati (API)

**Files:**
- Create: `src/actions/tasks.rs` (`ensure_default_statuses`, `copy_default_statuses`, `replace_statuses`), `src/http/handlers/projects.rs`, `src/http/handlers/task_statuses.rs`; Modify: `src/models/project.rs` (`ProjectPolicy`: `view_any` = `project.read`, `manage` = `project.manage`)
- Test: `tests/it/progetti.rs` (nuovo)

**Interfaces:**
- `tasks::ensure_default_statuses() -> Result<(), AppError>`: se l'ente non ha stati con `project_id` vuoto crea *Da fare* (open), *In corso* (open), *In attesa di risposta* (waiting), *Fatto* (closed), *Annullato* (closed), posizioni 0–4.
- `GET /projects?archived=bool` → `Vec<ProjectSummary { id, name, description, archived, open_count, waiting_count, overdue_count }>` (`overdue` = `due_on < oggi` e categoria non `closed`).
- `POST /projects` `{ name, description? }` → copia gli stati predefiniti nel progetto; `GET /projects/{project}` → `ProjectDetail { id, name, description, archived, statuses: Vec<Status { id, name, category, position }> }`; `PUT /projects/{project}` `{ name, description?, archived: bool }`.
- `GET /task-statuses` (predefiniti) e `PUT /task-statuses`, `PUT /projects/{project}/statuses` con `StatusesInput { statuses: Vec<{ id?: Uuid, name, category }>, moves: BTreeMap<Uuid, Uuid> }`: l'ordine della lista è la posizione; uno stato tolto che ha cose da fare va in `moves` (altrimenti `project.status_in_use`), la destinazione deve stare nella lista nuova; servono almeno un `open` e un `closed` (`project.statuses_incomplete`); nomi doppi → `project.status_duplicate`. Spostare in uno stato `closed` imposta `closed_at`.
- Lettura con `project.read`, scrittura con `project.manage`.

- [ ] **Passo 1: test che falliscono** — `progetti_e_stati`: un progetto nuovo ha i 5 stati predefiniti; cambiare gli stati predefiniti dell'ente non cambia quelli del progetto; togliere "In attesa di risposta" con una cosa da fare dentro, senza `moves` → 400 `project.status_in_use`; con `moves` verso "Da fare" → la cosa da fare è in "Da fare"; una lista senza stati `closed` → 400 `project.statuses_incomplete`; i conteggi di `GET /projects` (1 aperta, 1 in ritardo con `due_on` ieri); un account con solo `project.read` riceve 403 su `POST /projects`. (Le cose da fare dei test si inseriscono via API dopo il Task 8: finché non c'è, inserirle in SQL nella transazione dell'ente.)
- [ ] **Passo 2:** fallisce. **Passo 3:** implementare. **Passo 4:** passa; contratto rigenerato.
- [ ] **Passo 5: commit** `feat: progetti con stati propri copiati da quelli dell'ente`

### Task 8: Cose da fare (API)

**Files:**
- Modify: `src/actions/tasks.rs` (`can_see`, `can_work_on`, `move_to`), `src/models/task.rs` (`TaskPolicy`)
- Create: `src/http/handlers/project_tasks.rs` (nome del modulo per non confondersi con lo storico `tasks`), `src/http/handlers/task_files.rs`
- Test: `tests/it/progetti.rs`

**Interfaces:**
- `tasks::can_see(current: &CurrentAccount, task: Uuid) -> Result<bool, AppError>`: `project.read`, oppure la persona dell'account è in `task_assignee`.
- `tasks::can_work_on(...)`: come `can_see` (con `project.read` si lavora: decisione dell'utente). Eliminare e cambiare progetto: solo `project.manage`.
- `GET /tasks?project_id=&mine=bool&person_id=&organization_id=` → `Vec<TaskSummary { id, project_id, project_name, title, status_id, status_name, category, due_on, overdue, position, assignees: Vec<Named { id, name }>, contacts: Vec<Named + kind: "person"|"organization"> }>`. `mine=true` non chiede `project.read` e dà le non chiuse assegnate a me, ordinate per `due_on` (vuote in fondo) e progetto; gli altri filtri chiedono `project.read`, oppure `person.read` per `person_id`/`organization_id` limitato a quelle che posso vedere.
- `GET /tasks/{task}` → `TaskDetail` = `TaskSummary` + `description`, `created_at`, `files: Vec<AssetFile-like>`, e per ogni contatto citato `contact_points` con email e telefono principali e i `contact_point` (decisione dell'utente: chi è assegnato li vede anche senza `person.read`).
- `POST /tasks` `{ project_id?, title, description?, status_id?, due_on?, assignees: Vec<Uuid>, persons: Vec<Uuid>, organizations: Vec<Uuid> }`: senza `status_id` il primo `open` del progetto (o predefinito); lo stato deve essere del progetto (o predefinito se senza progetto): `task.status_invalid`; progetto archiviato: `project.archived`; crea con `project.read`, oppure con `person.write` se senza progetto. In fondo alla colonna.
- `PUT /tasks/{task}` (tutti i campi; `project_id` cambia solo con `project.manage`) e `POST /tasks/{task}/move` `{ status_id, position }`: `tasks::move_to(task, status, position)` inserisce alla posizione e rinumera la colonna da 0 senza buchi; entrando in `closed` imposta `closed_at`/`closed_by_person_id`, uscendone li svuota. `DELETE /tasks/{task}` con `project.manage`.
- Storico dei contatti (Task 6): `POST/PUT/DELETE /contact-logs` con `task_id` accettati anche da chi ha `tasks::can_work_on` su quella cosa da fare, senza `person.write`; `GET /contact-logs?task_id=` con `tasks::can_see`.
- Allegati: `GET|POST /tasks/{task}/files`, `GET|DELETE /task-files/{task_file}`, come `src/http/handlers/asset_files.rs` (stessi limiti, `crate::files::put(current.tenant.id, "cose-da-fare", &body)`), permesso `can_work_on`.

- [ ] **Passo 1: test che falliscono** — `cose_da_fare`: crea una cosa da fare con 2 assegnati e un contatto; un volontario senza `project.read` assegnato la vede in `GET /tasks?mine=true`, la apre (con i recapiti del contatto citato: il suo telefono compare in `contacts[0].contact_points`), la sposta in "Fatto" (`closed_at` impostato), non vede `GET /projects/{id}` (403) né un'altra cosa da fare dello stesso progetto (403); tolto dagli assegnati, `GET /tasks/{id}` gli dà 403. `ordine_nelle_colonne`: 5 cose in "Da fare", `move` della quinta a `position 0` → ordine 5,1,2,3,4 con posizioni 0..4. `progetto_archiviato`: `POST /tasks` → 400 `project.archived`. Stato di un altro progetto → 400 `task.status_invalid`. Il volontario assegnato registra un contatto con `task_id` della sua cosa da fare (201) ma non uno senza `task_id` (403). Allegato PDF caricato e riletto uguale; un file di testo → 400 `document.file_invalid`.
- [ ] **Passo 2:** fallisce. **Passo 3:** implementare. **Passo 4:** passa; contratto rigenerato.
- [ ] **Passo 5: commit** `feat: cose da fare con assegnati, contatti, allegati e ordine nelle colonne`

### Task 9: Anonimizzazione e fusione

**Files:**
- Modify: `src/actions/gdpr.rs` (`ERASE` e `anonymize`)
- Test: `tests/it/gdpr_persona.rs`, `tests/it/fusione.rs`

**Interfaces:**
- In `ERASE`: `("contact_point", "person_id")`, `("contact_log_party", "person_id")`, `("task_assignee", "person_id")`, `("task_contact", "person_id")`. In `anonymize`, prima di cancellare `task_contact`: nelle cose da fare che la citano `replace(title, '@' || nome_vecchio, '@' || nome_anonimo)` e lo stesso per `description`; dopo: `update contact_log set by_person_id = null where by_person_id = $1` e `delete from contact_log l where not exists (select 1 from contact_log_party p where p.contact_log_id = l.id)` limitato ai log che avevano la persona. Gli allegati restano con la cosa da fare.
- Fusione: nessun codice; servono solo i vincoli unici già messi nei Task 1–2.

- [ ] **Passo 1: test che falliscono** — `gdpr_persona.rs`, `anonimizzazione_dei_contatti`: Bea ha un punto di contatto, un contatto registrato solo con lei e uno con lei e il Comune, è citata in "Contattare @Bea Conti" ed è chi ha registrato un altro contatto; dopo l'anonimizzazione: nessun `contact_point` suo, il primo log non c'è più, il secondo resta col solo Comune, il titolo è "Contattare @Persona anonima xxxxxxxx", il terzo log ha `by_person_id` vuoto, e `audit_log` non ha più `before`/`after` con il suo `person_id` per quelle tabelle. `fusione.rs`, `fusione_con_cose_da_fare`: due doppioni assegnati alla stessa cosa da fare → dopo la fusione un solo assegnato (la persona tenuta); annullando la fusione tornano due.
- [ ] **Passo 2:** fallisce. **Passo 3:** implementare. **Passo 4:** passa.
- [ ] **Passo 5: commit** `feat: contatti e cose da fare nell'anonimizzazione`

### Task 10: Contatti nel web

**Files:**
- Create: `web/src/routes/(app)/organizzazioni/[id]/+page.ts`, `+page.svelte`, `contact-points-card.svelte` (riusabile, in `web/src/lib/components/contacts/contact-points-card.svelte`), `relations-card.svelte`, `contact-log-card.svelte`, `web/src/lib/components/contacts/contact-log-dialog.svelte`, `web/src/lib/components/contacts/contact-picker.svelte` (persone e organizzazioni insieme, sopra `person-picker.svelte` e `GET /organizations?q=`)
- Modify: `web/src/routes/(app)/organizzazioni/+page.svelte` (le righe portano alla scheda), `web/src/routes/(app)/persone/[id]/+page.svelte` (card dei punti di contatto), `relations-card.svelte` (campo ruolo), `timeline-card.svelte` (voce `contact.logged` con mezzo, oggetto, esito; pulsante "Registra un contatto"), `web/src/routes/(app)/impostazioni/organizzazione/relation-types-card.svelte` (origine del tipo; nuova card "Mezzi di contatto" che modifica l'elenco `contact_channels` con `PUT /option-lists/{id}` già esistente), `web/src/lib/modules.ts` (togliere `/(app)/organizzazioni` dal modulo `invoicing`: ora è anagrafica), `web/messages/*.json`

**Interfaces:**
- Consuma le API dei Task 4–6. La scheda dell'organizzazione mostra, se l'account ha `practice.manage`, le pratiche con `organization_id` dell'organizzazione (`GET /practices` già esistente, filtrata lato client se l'endpoint non ha il filtro) e, con il modulo `projects` acceso, le cose da fare (`GET /tasks?organization_id=`).

- [ ] **Passo 1:** implementare le pagine e le card con i componenti shadcn già usati nella scheda della persona.
- [ ] **Passo 2:** `npm --prefix web run check` e `npm --prefix web run check:i18n` passano.
- [ ] **Passo 3:** verifica nel browser su un ente `esempio-*` (`ops/dev.sh`, pagine sulla 5180): aggiungere un telefono a un'organizzazione, una relazione con ruolo, registrare un contatto e vederlo nella scheda e nella cronologia della persona; schermata.
- [ ] **Passo 4: commit** `feat: scheda dell'organizzazione, punti di contatto e storico nel web`

### Task 11: Progetti e cose da fare nel web

**Files:**
- Create: `web/src/routes/(app)/progetti/+page.ts`, `+page.svelte`; `web/src/routes/(app)/progetti/[id]/+page.ts`, `+page.svelte`, `board.svelte`, `project-settings-sheet.svelte`, `statuses-editor.svelte` (riusato da `web/src/routes/(app)/impostazioni/organizzazione` per gli stati predefiniti); `web/src/routes/(app)/cose-da-fare/+page.ts`, `+page.svelte`; `web/src/lib/components/tasks/task-sheet.svelte`, `mention-input.svelte`, `task-card.svelte`
- Modify: `web/src/lib/modules.ts` (sezione di menu "Progetti" con le schede Progetti e Le mie cose da fare), `web/src/routes/(app)/+page.svelte` (riquadro: mie scadute e in attesa, link a `/cose-da-fare`), `web/src/routes/(app)/persone/[id]/+page.svelte` (card "Cose da fare" con `GET /tasks?person_id=` e pulsante "Nuova cosa da fare" che precompila il contatto), `web/messages/*.json`

**Interfaces:**
- `mention-input.svelte`: props `value: string`, `contacts: {kind, id, name}[]` (bindabili); scrivendo `@` più almeno 2 lettere apre `contact-picker`; la scelta inserisce `@Nome` nel testo e aggiunge il contatto a `contacts`; le etichette sotto il campo si tolgono con ×.
- `board.svelte`: colonne per stato in ordine di `position`; trascinamento con le API HTML5 (`draggable`, `dragover`, `drop`) che chiama `POST /tasks/{id}/move`; su touch e da tastiera si cambia stato dal `select` del `task-sheet` (il trascinamento non è l'unico modo). Filtro per assegnato. Scadute non chiuse con il badge `destructive`.
- `task-sheet.svelte`: titolo con `mention-input`, descrizione (textarea), stato, scadenza, assegnati (`person-picker` multiplo), allegati (come `document-file.svelte`), storico dei contatti nati da lei. Spostando una cosa con contatti in uno stato `waiting` o `closed` apre `contact-log-dialog` precompilato (parti = contatti, oggetto = titolo), con "Salta".

- [ ] **Passo 1:** implementare.
- [ ] **Passo 2:** `npm --prefix web run check` e `check:i18n` passano.
- [ ] **Passo 3:** verifica nel browser su `esempio-*`: creare un progetto, cambiare uno stato solo lì, creare "Contattare @…" con due assegnati, trascinarla in "In attesa di risposta" e registrare il contatto, vederla in "Le mie cose da fare" e nella home, provare su viewport mobile; schermate.
- [ ] **Passo 4: commit** `feat: progetti, colonne e le mie cose da fare nel web`

### Task 12: Chiusura

**Files:**
- Modify: `docs/migrazione-laravel.md` (una voce: contatti e progetti, tabelle nuove, passaggio di consegne tolto), `PRODUCT.md` se elenca le funzioni

- [ ] **Passo 1:** suite completa `ENV_FILE=.env.testing ops/cargo.sh test`, `ops/cargo.sh clippy --all-targets -- -D warnings`, `ops/cargo.sh fmt --check`, `npm --prefix web run check`, `npm --prefix web run check:i18n`: tutto verde.
- [ ] **Passo 2:** `ops/cargo.sh run -q -- openapi | diff - web/src/lib/api/openapi.json` vuoto.
- [ ] **Passo 3: commit** `docs: contatti e progetti nel diario`

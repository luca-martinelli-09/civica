# Registrazione delle famiglie a step, personalizzabile

Richiesta di Luca (16/12/2026): nella pagina `/registrati` chiedere anche gli altri dati (sesso,
codice fiscale, data di nascita, campi personalizzati obbligatori, privacy e consensi…), con un
flusso a step che chiede pochi dati alla volta, e in Impostazioni una pagina «Personalizza pagina
di registrazione» per comporre il flusso, con testi informativi aggiuntivi.

Scelta: si fanno entrambe le cose. Il flusso a step ha un **flusso predefinito** (usato finché
l'ente non lo personalizza) e un **editor** in Impostazioni.

## Branch e regole

- Branch `registrazione-a-step` da `integrazione`, worktree `.worktrees/registrazione-a-step`.
- Seguire AGENTS.md: RLS, contratto OpenAPI identico (rigenerare `web/src/lib/api/openapi.json`
  e i tipi con `npm run gen:api`), errori `{"error":{"code","detail"}}`, `crate::http::Valid`,
  commenti e commit in italiano, convenzionali. Nomi file in inglese. Pulsanti distruttivi rossi.
  Riordino sempre con drag & drop (`#lib/components/app/sortable-list.svelte`).
- Migrazione: **0121** (la 0120 è presa da `avvisi-portale`); prima di unire controllare che il
  numero sia ancora libero su integrazione.
- Prove nel browser solo sugli enti `esempio-*` (mai banda-sona/bandadisona: dati reali con minori).

## Modello del flusso

Una colonna `family_signup_flow jsonb null` su `platform.tenant` (accanto a `family_signup`).
`null` = flusso predefinito. Forma (serde, `#[serde(tag = "type")]` per le voci):

```json
{ "steps": [
  { "id": "s1", "title": "Chi sei", "text": "facoltativo, testo semplice con a capo",
    "items": [
      { "type": "field", "field": "first_name", "required": true },
      { "type": "field", "field": "last_name", "required": true },
      { "type": "field", "field": "email", "required": true },
      { "type": "field", "field": "tax_code", "required": false },
      { "type": "custom", "key": "taglia_maglia", "required": true },
      { "type": "consent", "kind": "privacy", "required": true },
      { "type": "text", "title": "facoltativo", "body": "testo informativo" }
    ] }
] }
```

- `field.field` ∈ `first_name`, `last_name`, `email`, `phone`, `sex`, `birth_date`,
  `birth_place` (con comuni suggeriti), `birth_country`, `tax_code` (con «Calcola»),
  `citizenship`, `address` (un blocco: via, CAP, comune, provincia, paese).
- `custom.key`: un campo personalizzato **attivo** delle persone (qualsiasi accesso all'area
  riservata: l'ente l'ha scelto apposta). Anche quelli `special` (cifrati).
- `consent.kind`: un tipo di consenso non archiviato (`consent_kinds::all`). Si mostra
  ogni informativa **in vigore** di quel tipo (una per entità, nella lingua dell'ente se c'è),
  ciascuna con la sua casella e «Leggi» che apre il testo. Obbligatoria se `required` della voce
  **o** del tipo. Senza informativa in vigore la voce non compare nel flusso pubblico.
- `text`: titolo facoltativo e testo (max 4000 caratteri), solo testo semplice con a capo
  (niente HTML: si rende con `white-space: pre-line`).

Regole al salvataggio (400 `signup_flow.invalid` con `detail` che dice cosa):
1–8 step; ogni step con titolo (max 80) e almeno una voce; max 30 voci per step;
`first_name`, `last_name`, `email` presenti **una volta** e sempre obbligatori (anche se il client
manda `required: false`); ogni campo/chiave/tipo al massimo una volta in tutto il flusso; chiavi e
tipi esistenti. Gli `id` degli step li genera il client (stringhe brevi) e servono solo al
riordino.

Flusso predefinito (in codice, `default_flow()`):
1. «Chi sei»: nome, cognome, codice fiscale (con «Calcola»), email, tutti obbligatori.
2. «I tuoi dati»: sesso, data di nascita, luogo di nascita, paese di nascita,
   telefono (tutti facoltativi) + i campi personalizzati attivi `required` delle persone.
3. «Consensi»: i tipi di consenso non archiviati con `required` (privacy, regolamento…).
Gli step che risultano vuoti nel flusso pubblico si tolgono.

## API

- `GET /tenant/family-signup` (permesso `structure.manage`): `{ enabled, flow, customized }`
  dove `flow` è quello salvato o il predefinito, più i cataloghi per l'editor:
  `custom_fields` (key, label, type, required, group name), `consent_kinds` (code, name, required,
  `in_force`: c'è almeno un'informativa in vigore).
- `PUT /tenant/family-signup` resta per acceso/spento (compatibile); nuovo
  `PUT /tenant/family-signup/flow` con `{ flow: Flow | null }` (`null` = torna al predefinito).
- `GET /public/family-signup` (senza accesso, 404 se la registrazione è spenta): il flusso
  **risolto** da mostrare: step con voci arricchite — campi personalizzati con label, help, type,
  options (voci attive degli elenchi, come `PortalField`), required; consensi con
  `notices: [{ id, title, body, version, entity_name }]`; testi.
- `POST /public/family-signup` (esiste): `FamilySignup` si allarga, compatibile:
  `first_name`, `last_name`, `email` + facoltativi `phone`, `sex`, `birth_date`, `birth_place`,
  `birth_country`, `tax_code`, `citizenship`, `street`, `postal_code`, `city`, `province`,
  `country`, `custom: {key: value}`, `consents: [notice_id]`.
  Controlli **subito** (così l'utente vede gli errori): voci obbligatorie del flusso presenti
  (400 `family_signup.required_missing` con `fields`), dati della persona validati come nella
  scheda (`persons::validate`, anche coerenza del codice fiscale), valori personalizzati con
  `check_value`, campi/consensi non nel flusso rifiutati, informative obbligatorie tutte accettate
  (`family_signup.consent_required`), se c'è la data di nascita serve la maggiore età
  (`family_signup.adult_only`: la registrazione è dell'adulto; i figli si aggiungono dopo dal
  portale). Risponde sempre 204 come oggi, senza rivelare chi ha un account.
- `GET /public/places?q=` e `POST /public/tax-code`: come `/places` e `/tax-code` ma senza
  accesso (servono a comuni suggeriti e «Calcola» nella registrazione), con limiti per IP in
  `guard.rs` (es. 120/600 e 30/600). Riusare la stessa logica.

## Quando i dati si scrivono: dopo la conferma dell'email

Oggi la persona nasce subito (solo nome, cognome, email) e arriva il link dell'invito. Si tiene
così, ma **il resto** (anagrafica, campi personalizzati, consensi) si salva in attesa e si applica
solo quando la persona apre il link e sceglie la password: così nessuno può scrivere dati o
consensi a nome di un altro conoscendone nome ed email, e il consenso resta legato all'account.

- Tabella `family_signup_request` (dell'ente, RLS come le altre, audit, grant app_user):
  `tenant_id`, `id`, `person_id` (FK person, cascade), `payload_enc bytea` (JSON cifrato con
  `crypto::encrypt` e contesto `family_signup`: può contenere dati particolari), `created_at`.
  Una sola riga per persona (unique `tenant_id, person_id`): una nuova registrazione sostituisce.
- `POST`: account attivo → solo il link di accesso (come oggi), niente dati salvati; account
  invitato o persona senza account → si salva/sostituisce la richiesta e si manda l'invito;
  sospeso/chiuso → nulla.
- `invitation_acceptances::store`: dopo `activate`, se c'è una richiesta per la persona
  dell'account la si applica nella stessa transazione e la si cancella:
  anagrafica **solo nei campi vuoti** (non si sovrascrive ciò che la segreteria ha già scritto);
  campi personalizzati solo le chiavi senza valore (`write`, che cifra gli special); per ogni
  informativa accettata un atto di consenso con `record_act(person, …, "online", Some(account))`
  (salta se l'informativa nel frattempo è ritirata). Un errore qui non deve impedire l'accesso:
  si registra nel log e si cancella la richiesta.
- Le richieste più vecchie di 30 giorni si cancellano nel lavoro periodico notturno esistente
  (se ce n'è uno adatto per l'ente; altrimenti alla prossima registrazione della stessa persona).

## Pagina pubblica `/registrati` (web)

- Stessa card di oggi (`AuthCard`), ma a step: in alto «Passo 2 di 4 · I tuoi dati» e una barra
  di avanzamento sottile; titolo dello step, testo dello step, voci. In fondo «Indietro»
  (outline) e «Avanti»; sull'ultimo step «Registrati». Su telefono a tutta larghezza.
- «Avanti» controlla le obbligatorie dello step **nel browser** (messaggi sotto il campo con
  `field-errors`), senza chiamare l'API; gli errori del server all'invio riportano allo step del
  primo campo con errore.
- Campi come in `portale/dati/modifica`: sesso con `Choice`, data con `DatePicker birth`, luogo
  di nascita con suggerimenti (`/public/places`), paesi con bandierina (`SearchChoice`), codice
  fiscale con «Calcola» (`/public/tax-code`), indirizzo a 6 colonne; campi personalizzati con
  `CustomFieldInputs`.
- Consenso: casella + titolo dell'informativa + «Leggi» che apre il testo in una finestra
  (riusare/adattare `portale/dati/notice-dialog.svelte`); con più entità si vede il nome
  dell'entità.
- Testi: riquadro informativo discreto (titolo + testo `pre-line`).
- Dopo l'invio: come oggi «Controlla l'email», con in più «I dati inseriti si salvano quando
  apri il link e scegli la password».
- Si torna indietro senza perdere i dati (stato in memoria). Se la card è larga: va bene
  `max-w-lg` per gli step con indirizzo.

## Impostazioni: «Personalizza pagina di registrazione»

- Pagina dedicata `/(app)/impostazioni/registrazione` (pagina, non pannello laterale), voce nel
  menu Impostazioni in `lib/modules.ts` vicino a Organizzazione; dalla card esistente
  `family-signup-card.svelte` un pulsante «Personalizza la pagina di registrazione».
- In cima: interruttore «Le famiglie si registrano da sole» (lo stesso di oggi) e link a
  `/registrati` per vederla.
- Elenco degli step **trascinabili** (sortable-list); ogni step è una card con titolo modificabile,
  testo facoltativo, elenco delle voci trascinabile (anche fra step diversi non serve: c'è
  «Sposta in…» nel menu della voce), per ogni voce: etichetta, tipo (badge), interruttore
  «Obbligatorio» (bloccato acceso per nome/cognome/email e per i consensi obbligatori del tipo),
  menu ⋯ con Sposta in step…, Rimuovi (rosso; non per nome/cognome/email).
- «Aggiungi» nello step: Dato anagrafico (quelli non ancora usati), Campo personalizzato (quelli
  non usati, raggruppati), Consenso (tipi non usati; quelli senza informativa in vigore con nota
  «nessuna informativa pubblicata: non comparirà»), Testo informativo.
- «Aggiungi step», «Elimina step» (rosso, chiede conferma se ha voci).
- In fondo, sticky come nel resto del back-office: Annulla / Salva; e «Ripristina il predefinito»
  (chiede conferma).
- Anteprima: link «Apri la pagina di registrazione» in una nuova scheda (basta così).

## Test (tests/it)

- Flusso: salvataggio valido, regole violate (manca email, doppione, chiave inesistente, tipo
  archiviato), `null` torna al predefinito, permesso `structure.manage`.
- Pubblico: GET risolto (consenso senza informativa sparisce, step vuoto sparisce), 404 se spento.
- POST: obbligatorie mancanti, consenso obbligatorio non dato, minore, CF incoerente, campo non
  nel flusso; richiesta cifrata salvata; account attivo → nessuna richiesta.
- Accettazione invito: applica anagrafica solo nei vuoti, campi personalizzati (anche special),
  consensi con canale `online` e account; la richiesta sparisce; richiesta con informativa
  ritirata non blocca l'accesso.
- Controlli finali: `ops/cargo.sh test` (tutto), clippy `-D warnings`, fmt, contratto OpenAPI
  identico, `npm --prefix web run check`, eslint sulle cartelle toccate.

## Consegna

- Commit piccoli sul branch `registrazione-a-step`, niente push, niente merge (lo decide Luca).
- Migrazione applicata al database di sviluppo `gestionale` con backup prima
  (`pg_dump` col superutente nel container), come nei lavori precedenti.
- Schermate (enti `esempio-*`): ogni step della registrazione su computer e telefono, editor in
  Impostazioni, in `storage/screenshots/registrazione/` (o simile) e un resoconto
  `docs/reports/lavori-2026-12-16-registrazione.md`.

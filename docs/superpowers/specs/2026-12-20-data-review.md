# Revisione obbligatoria di dati e consensi nel portale (20/12/2026)

Richiesta di Luca (20/12): chi ha un account e non ha espresso un consenso, o ha un consenso su una
versione vecchia dell'informativa, entrando nel portale deve essere obbligato a rivederli. In più la
segreteria deve poter chiedere a una persona di rivedere i propri dati (dall'anagrafica, anche in
blocco, con una motivazione): la persona viene portata alla modifica dati/consensi con un messaggio,
può confermare anche senza cambiare nulla e la richiesta si chiude.

Scelta (lasciata a noi da Luca): **non un flag, ma richieste di revisione** con motivazione e storico
(chi l'ha chiesta, quando, chi l'ha confermata e quando). Al massimo una aperta per persona.

## 1. Dati

Migrazione nuova (numero libero successivo, oggi 0140; ricontrollare prima di unire):
tabella `data_review_request`:
- `id uuid pk`, `tenant_id` (FK ente, RLS FORCE come le altre tabelle per ente), `person_id` (FK person),
- `reason text not null` (1..1000 caratteri, trim),
- `created_by_account_id uuid null`, `created_at timestamp` (utc),
- `completed_at timestamp null`, `completed_by_account_id uuid null`.
- indice unico parziale: una sola aperta per persona (`where completed_at is null`).
Permessi DB/grant come le altre tabelle (vedi migrazioni recenti, es. 0138). Applicare la migrazione
anche al db di sviluppo `gestionale` (ambiente di staging: si può, con backup prima).

## 2. API segreteria

Seguire le convenzioni di AGENTS.md (sotto-risorse REST, `Valid<T>`, errori `{"error":{"code"}}`,
policy, contratto OpenAPI rigenerato).
- `GET /persons/{person}/data-reviews` (person.read): tutte, la più recente prima, con nome di chi
  l'ha chiesta e di chi l'ha confermata, e `reachable: bool` a livello di persona? -> meglio un campo
  nella risposta della lista o un endpoint unico che restituisce `{ reachable, items }`:
  `reachable` = la persona ha un account, oppure ha un tutore con account che può modificarne i dati
  nel portale (stessa logica di `actions::portal::family`). Serve alla scheda per avvisare
  «nessuno può vederla nel portale».
- `POST /persons/{person}/data-reviews` `{reason}` (person.write) -> 201; 409 `data_review.open_exists`
  se ce n'è già una aperta.
- `PATCH /persons/{person}/data-reviews/{review}` `{reason}`: solo se aperta (409 `data_review.closed`).
- `DELETE /persons/{person}/data-reviews/{review}`: solo se aperta (409 `data_review.closed`); quelle
  confermate restano come storico.
- Modifica in massa (`src/actions/bulk.rs`): nuova azione `("persons", "request_review")` con
  `values {reason}`, permesso PERSON_WRITE. Valore toccato = motivo della richiesta aperta o null.
  `write`: con un motivo crea la richiesta aperta (o aggiorna il motivo di quella aperta); con null
  (annullo) elimina la richiesta aperta. Così l'annullo salta chi nel frattempo ha già confermato
  (`bulk.changed`). In anteprima salta con `data_review.unreachable` chi non è raggiungibile nel
  portale (vedi sopra), oltre a `bulk.unchanged`. Aggiornare il testo delle istruzioni MCP in
  `src/mcp.rs` (elenco azioni di bulk-changes) e la tabella delle ragioni nel web.
- OData: se è semplice, proprietà booleana `dataReviewOpen` su `persons` (filtro ed esportazioni
  «chi non ha ancora confermato»).

## 3. API portale

Chi deve rivedere, per l'account che accede: le persone di `family(current.person_id)` per cui
l'account agisce, con le stesse regole di `missing_consents` in `portal_profile_gaps.rs`
(sé stesso; un figlio solo se l'account è fra i `signing_guardians`; per sé solo i consensi con
`subject_decides`, per il figlio quelli del tutore).

Un consenso va rivisto se (da `consents_of`): nessun atto (`history` vuoto), oppure l'ultimo atto è
su una versione diversa da quella in vigore (`older_version` / versione dell'ultimo atto), oppure,
per sé, lo stato è `to_confirm` (diventato maggiorenne con il solo consenso del tutore).
Una richiesta di revisione dati conta solo se l'account può modificare i dati di quella persona
(`editable` del profilo portale).

- `GET /portal/review` -> `Vec<PortalReview>`, chi accede per primo, poi i figli:
  `{ person: PortalPerson (o id, nome, cognome, relation), editable, requests: [{id, reason, created_at}],
     consents: Vec<PersonConsent> (solo quelli da rivedere) }`. Solo le persone con qualcosa da fare.
- `POST /portal/people/{person}/review` `{ consents: [{notice_id, granted, declaration}] }`:
  ricalcola cosa c'è da rivedere; ogni consenso da rivedere deve esserci (400 con `fields`,
  `review.consent_missing`); un tipo obbligatorio (`required`) va dato (`granted: true`, altrimenti
  400 `consent.required`); notice_id non da rivedere -> 400. Registra gli atti come fa
  `portal_consents::store` (stessa funzione `record_act`, stessa regola della dichiarazione
  `one_with_declaration`), poi chiude le richieste aperte della persona (`completed_at`,
  `completed_by_account_id`). Tutto nella transazione della richiesta. 204.
  Il salvataggio dei dati anagrafici resta sugli endpoint esistenti (profile e custom), chiamati
  prima dal web.

## 4. Web — portale

- `web/src/routes/portale/+layout.ts`: dopo `/me` e `/portal/family` chiede `/portal/review`; se
  non è vuoto e la pagina non è `/portale/revisione`, `redirect(307, '/portale/revisione')`.
  (Così vale al login e a ogni navigazione finché non si conferma.)
- Pagina nuova `/portale/revisione`: una persona alla volta (la prima della lista), con «1 di N» se
  sono più di una. Titolo «Rivedi i tuoi dati» / «Rivedi i dati di {nome}». In alto un Alert col
  messaggio: se c'è una richiesta, «La segreteria ti chiede di controllare che i dati siano giusti»
  e le motivazioni; se ci sono consensi, «Ci sono informative nuove o aggiornate: leggile e scegli».
  - Se c'è una richiesta ed è `editable`: il modulo dei dati, LO STESSO di `/portale/dati/modifica`
    (estrarre campi + salvataggio in un componente condiviso, niente copia), precompilato.
  - Consensi da rivedere: titolo, badge «Obbligatorio» / «Aggiornata» (c'era un atto su una versione
    precedente), «Leggi l'informativa» (NoticeDialog esistente), scelta Acconsento / Non acconsento
    (gli obbligatori solo «Ho letto e acconsento», da spuntare); dichiarazione dell'altro tutore come
    in consents-card quando serve.
  - In fondo, barra sticky come le altre pagine di modulo: un solo pulsante primario «Conferma»,
    attivo anche senza modifiche; «Esci» (logout) come azione secondaria. Niente «Annulla».
  - Dopo la conferma: si ricarica; se resta qualcuno si passa al successivo, altrimenti al portale
    con un messaggio di conferma.
- Stile: come il resto del portale (card, spaziature, mobile con barra flottante, tema scuro).

## 5. Web — gestionale

- Scheda persona: card «Revisione dei dati» (nella sezione dei consensi/privacy o accesso, dove sta
  meglio): pulsante «Chiedi di rivedere i dati» (dialog col motivo; lo stesso form in modifica),
  elenco delle richieste con stato (Aperta / Confermata il … da …), menu ⋯ con Modifica ed Elimina
  (conferma, rosso) sulle aperte. Avviso se `reachable` è falso.
- Elenco Persone: nella finestra di modifica in blocco (`bulk-edit-dialog.svelte`) la voce
  «Chiedi di rivedere i dati» con il motivo; anteprima e annullo come le altre azioni.
- Se fatta la proprietà OData, il filtro nell'elenco persone.

## 6. Prove e chiusura

- Test d'integrazione nuovi in `tests/it/` (file inglese, es. `data_review.rs`): CRUD e 409,
  modifica in massa (anteprima, esecuzione, annullo, saltati), `GET /portal/review` (nessun atto,
  versione nuova dell'informativa, tutto a posto, to_confirm, figlio con tutore firmatario e no),
  `POST .../review` (incompleto, obbligatorio rifiutato, chiusura delle richieste), isolamento fra enti.
- Tutti i controlli della CI in locale: `ops/cargo.sh fmt --check`, clippy `-D warnings`, test,
  contratto OpenAPI identico; web build, lint, check, check:i18n, gen:api. Testi in it/en/de.
- Schermate su un ente `esempio-*` (mai `gestionale` per prove): pagina di revisione computer e
  telefono, scheda persona, modifica in blocco. In `storage/screenshots/2026-12-20-data-review/`.
- Resoconto `docs/reports/work-2026-12-20-data-review.md`; aggiornare i documenti in `docs/` che
  descrivono consensi/portale.
- Branch `data-review`, commit convenzionali in italiano, alla fine unione in `main` (niente push).

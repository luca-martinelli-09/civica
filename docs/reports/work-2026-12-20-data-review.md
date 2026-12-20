# Revisione obbligatoria di dati e consensi — 20/12/2026

Richiesta di Luca: chi ha un account e non ha dato i consensi, o li ha dati per una versione
vecchia, al login deve rivederli; la segreteria deve poter obbligare una persona a rivedere i
propri dati, con un messaggio, e la persona può confermare anche senza cambiare nulla.
Specifica: `docs/superpowers/specs/2026-12-20-data-review.md`.

## Scelta: richieste con motivo, non un flag

Al posto del flag sulla persona c'è una tabella di richieste (`data_review_request`) con il
motivo, chi l'ha chiesta e quando, chi l'ha confermata e quando. Il flag non avrebbe detto né
perché né se la persona ha davvero confermato; le richieste sì, e si creano anche in blocco.
Al più una aperta per persona: una seconda richiesta in blocco ne aggiorna il motivo.

## Cosa fa

- **Portale** — `GET /portal/review` elenca le persone da rivedere (sé e i figli per cui chi
  accede firma): consensi mai dati, versione dell'informativa cambiata, consensi del tutore da
  confermare da maggiorenne, richieste aperte della segreteria. Il layout del portale porta a
  `/portale/revisione` da qualunque pagina finché l'elenco non è vuoto. La pagina mostra il
  motivo, il modulo di «I miei dati › Modifica» (ora componente condiviso,
  `portale/dati/profile-fields.svelte`) se c'è una richiesta e chi accede può modificare i dati,
  e i consensi da dare. «Conferma» salva i dati, registra i consensi
  (`POST /portal/people/{person}/review`, canale `online`) e chiude le richieste; «Esci» per
  uscire senza confermare.
- **Segreteria** — nella scheda della persona, sezione «Accesso e privacy», la card «Revisione
  dei dati»: chiedi, modifica il motivo, annulla; storico con chi ha chiesto e chi ha confermato.
  API `GET/POST /persons/{person}/data-reviews`, `PATCH/DELETE /persons/{person}/data-reviews/{review}`.
- **In blocco** — in Anagrafica, «Modifica» › «Chiedi di rivedere i dati» con il motivo; salta chi
  nessuno vede nel portale (nessun account suo né di un tutore che può iscriverlo). Annullabile
  dalla pagina delle modifiche in blocco. Anche via MCP (`persons.request_review`).
- **Filtri** — «Revisione dei dati da confermare» nei filtri dell'anagrafica
  (`data_review_open`) e `dataReviewOpen` in `query_data`.
- La cancellazione GDPR toglie anche le richieste.

## Correzione trovata strada facendo

Nel dialogo della modifica in blocco, scegliere una voce diversa dalla prima la riportava subito
alla prima (l'effetto di apertura leggeva la scelta e ripartiva). Corretto con `untrack`: c'era
già prima, si vedeva con un campo personalizzato o l'archivio.

## Controlli

- `cargo fmt --check`, `clippy --all-targets -D warnings`: puliti.
- Test: 156 unitari e 404 d'integrazione passati (1 ignorato, come prima). Nella prima corsa
  completa 5 test sui PDF (`document_templates`, `import_export`, `statements`) davano 503
  perché il container di Gotenberg (`pdf`) era fermo: l'ho avviato (`docker compose start pdf`)
  e rifatti da soli passano. Nuovo test `tests/it/data_review.rs`.
- Contratto OpenAPI identico byte per byte; `gen:api` senza differenze.
- Web: `build`, `lint`, `check` (0 errori), `check:i18n` (5580 chiavi, it/en/de).

## Database di sviluppo

Backup prima: `storage/backup-dev/gestionale-prima-di-0140-20261220-2120.dump` (`pg_dump -Fc`).
La migrazione ha applicato anche la `0139_export_and_notification_security`, che era già in main
ma non ancora sul database di sviluppo, e la `0140_data_review_requests`.

## Prova nel browser (ente `esempio-sport`)

API del worktree su 3120 e pagine su 5190, senza worker né scheduler. Ho creato Sara Neri
(`sara.neri@esempio.invalid`) con un account senza consensi.

1. Login di Sara → `/portale/revisione`; da `/portale/pagamenti` si torna lì. «Conferma» senza
   scelte: errore sul consenso obbligatorio. Con le scelte → `/portale`, «Grazie, dati confermati».
2. In blocco su quattro persone con il motivo: due cambiano, due saltate («nessuno la vede nel
   portale»).
3. Login di Sara → la pagina mostra il motivo e il modulo dei dati; «Conferma» senza modifiche →
   `/portale`.
4. Scheda di Sara: la richiesta risulta «Confermata il 20 dic 2026, 21:26 da Sara Neri».

Schermate in `storage/screenshots/2026-12-20-data-review/`: `01-revisione-consensi-*`
(computer, telefono, errore, confermata), `02-revisione-richiesta-*` (computer, telefono),
`03-modifica-in-blocco*` (scelta, anteprima, esito), `04-scheda-persona.png`.

## Punti aperti

- Il server rifiuta il primo consenso che manca, quindi l'errore compare sotto un consenso alla
  volta.
- Chi entra con un figlio da rivedere e non può modificarne i dati (tutore che non iscrive) vede
  solo i consensi; la richiesta della segreteria resta aperta finché non la conferma chi può.
- Nessuna email o notifica quando si crea una richiesta: la persona la vede al prossimo accesso.
- Sara Neri resta nell'ente `esempio-sport` come persona di prova.

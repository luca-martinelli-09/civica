# Unione dei rami, pulizia e riavvio (16/12/2026)

Tutto in locale, senza push (il repository non ha un remote).

## Unione

Nessun merge da fare: `avvisi-portale`, `elenchi-odata`, `lettere-incarico`, `registrazione-a-step`,
decadenza in blocco, incassi modificabili, inventario in blocco e RASD erano già in `integrazione`
(`e545ce7`), e `main` era allo stesso commit. Nessuna modifica in sospeso, nessuno stash.

Rami tolti con `git branch -d`, perché già uniti: `avvisi-portale` (`15f584f`), `lettere-incarico`
(`e9321e1`), `registrazione-a-step` (`e545ce7`). Si ricreano con `git branch NOME HASH`. Non c'erano
worktree oltre alla cartella principale.

## Controlli

- Backend: 140 test unitari e 366 d'integrazione passati, 1 saltato (richiede l'estrazione da
  CiviCRM). `clippy` e confronto del contratto OpenAPI non ripetuti: il codice Rust non è cambiato.
- Web: tipi, build, lint, traduzioni (5197 chiavi) e 58 test unitari passati. Non eseguiti i test del
  browser in `web/e2e`.
- Database `gestionale`: 46 migrazioni su 46 già applicate, fino alla `0121`. Non toccato, nessun
  backup nuovo.

## Corretto

- `ops/dev.sh` allo stop lasciava accesi i container di API, code e scheduler, e la porta 3110 restava
  occupata. Ora li ferma, provato con uno stop e un riavvio.
- `npm run lint` si fermava su tre file generati da inlang, e quindi non arrivava a eslint.

## Spostato

- I resoconti datati sono in `docs/reports/`, con i riferimenti aggiornati; in `docs/` restano i
  documenti da tenere aggiornati.
- Le schermate (fuori da git) sono tutte in `storage/screenshots/`: `avvisi-portale`, `lettere`,
  `registrazione` e `registrazione-prima-versione`.
- Tolta una vecchia cache di eslint da `.worktrees/`.

## Da decidere

- `.worktrees/registrazione-a-step-tolti-2026-12-16` (`.env` e file degli enti del worktree tolto) e
  `.worktrees/spec-registrazione-a-step.md` (bozza della specifica, diversa da quella in `docs/`).
- Le specifiche già realizzate in `docs/superpowers/specs/`.
- I container spenti `gestionale-asd-db-1` e `gestionale-asd-pdf-1` e il volume `gestionale-asd_db-data`
  della vecchia versione: la sua cartella non c'è più, il volume contiene ancora i dati.
- I nomi italiani di migrazioni e documenti: in `AGENTS.md` non c'è una regola per i nomi in inglese, e
  il nome di una migrazione è registrato nel database, quindi rinominarla la farebbe rieseguire.

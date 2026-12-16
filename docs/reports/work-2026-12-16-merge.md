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

## Nomi in inglese

Documenti, dati, script di carico, test del browser e test d'integrazione hanno il nome in inglese, con i
riferimenti aggiornati. La regola è in `AGENTS.md`. Restano in italiano le migrazioni (il nome è
registrato nel database; i loro commenti citano ancora i vecchi nomi dei documenti), le cartelle delle
rotte web (sono gli URL) e `profiles/banda.yaml` e `profiles/oratorio.yaml` (il nome è il codice del profilo).

## Vecchia versione tolta

Con l'ok di Luca: container `gestionale-asd-db-1` e `gestionale-asd-pdf-1`, rete
`gestionale-asd_default`, volume `gestionale-asd_db-data`, e i resti in `.worktrees/`.

Prima, dump di tutti i database in `/home/luca/backup-gestionale/2026-12-16-vecchia-versione/`
(`gestionale`, `gestionale_old`, `gestionale_iso`, `gestionale_wt`, più `globals.sql` con i ruoli).
Ripristinati in un Postgres vuoto: stesse righe in ogni tabella. Per riaprirne uno: `globals.sql` con
`psql`, poi `createdb` e `pg_restore -d NOME NOME.dump`.

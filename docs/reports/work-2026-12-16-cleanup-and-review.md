# Via la «Rete», unione in main, pulizia e revisione (16/12/2026)

Tutto in locale, senza push.

## Da decidere

1. **I controlli a livello «Blocca» non bloccano.** In Impostazioni › Regole un controllo di coerenza
   può avere il livello `block` e i momenti in cui scatta (`enforce_on`), ma la funzione che lo applica
   (`checks::enforce`) la chiamano solo i test: iscrizioni, presenze, incassi e prenotazioni non la
   usano. Il controllo si vede soltanto come avviso nella scheda. Da collegare alle operazioni, o da
   togliere dall'interfaccia.
2. **Tabelle della Rete nel database di sviluppo.** Sono ancora lì, vuote. Si tolgono con
   `ops/dev-db-network.sql`, dopo un backup. Nessun ruolo di `gestionale` ha il permesso
   `network.manage`; in un altro database che lo avesse, lo script lo toglie, altrimenti quel ruolo non
   si salva più. Provato su una copia del solo schema, poi eliminata.

## Unione

In `integrazione` e poi in `main`: rimozione della Rete, correzione del rendiconto per gli anni
vecchi (`fdf780c`), temi, app installabile e tessera. Nessuna migrazione in sospeso (47 su 47).

Rami tolti perché già uniti (si ricreano con `git branch NOME HASH`): `avvisi-primo-piano` ccf78d0,
`documenti-portale` 7015eea, `elenchi-area-esportazioni` 5c85b96, `fix/rendiconti-anni-vecchi` fdf780c,
`modifica-ed-elimina` 4942d7f, `portale-primo-piano` ed57f2c, `registrazione-account-attivo` f642e6e,
`rimozione-rete` 299a0a0, `temi-pwa-tessera` d694684.

## Pulizia

- File fuori da git: schermate della prima versione della registrazione, appunti di lavoro in
  `.superpowers/`, cartelle vuote `docs/legale`, `ops/carico` e `.worktrees`. Le altre schermate, i
  backup e `storage/backup-dev` (dati reali) non sono stati toccati.
- Codice morto: `sql::is_row_not_found`, `Enrollment::attends`, `api_keys::SCOPES` e 26 testi del web
  che nessuna pagina usa, nelle tre lingue. La ricerca è per nome: il codice usato solo da altro codice
  morto può essere sfuggito.

## Revisione del codice e della sicurezza

Fatta sulle modifiche dopo la verifica di stamattina (`e91ea22`). Letti per intero i punti esposti:
registrazione delle famiglie e suoi dati in attesa, tema, icona e manifest, tessera, allegati delle
comunicazioni, avvisi, campi decisi dall'ente nelle esportazioni OData, eliminazioni. Dei permessi è
stato controllato ogni handler cambiato. Il resto, e soprattutto le pagine web, non è stato riletto riga
per riga. `/security-review` non parte senza un remote: la stessa revisione è stata fatta a mano.

- **Corretto (media)**: le anteprime HTML dei documenti, aperte da sole nel browser, eseguivano gli
  script scritti nel modello, col dominio e la sessione di chi guarda. Ora hanno
  `Content-Security-Policy: sandbox`. Serviva comunque il permesso di scrivere il codice dei modelli.
- **Selettore di colore** (`@dayflow/blossom-color-picker` 2.5.1, MIT): versione fissata, niente script
  d'installazione, nessuna chiamata in rete nel pacchetto. `npm audit` sulle dipendenze di produzione:
  nessuna vulnerabilità.
- Nessun altro problema di sicurezza trovato nelle parti lette.

## Controlli

- Dopo le correzioni: 144 test unitari e 380 d'integrazione passati, 1 saltato (richiede l'estrazione da
  CiviCRM); `clippy` senza avvisi, contratto OpenAPI identico.
- Web: tipi, lint, traduzioni (5234 chiavi) e 60 test unitari passati. Non eseguiti i test del browser in
  `web/e2e`, né una prova a mano delle pagine.
- `ops/dev.sh` non è stato riavviato: l'API in esecuzione è ancora quella di prima, con le rotte della Rete.

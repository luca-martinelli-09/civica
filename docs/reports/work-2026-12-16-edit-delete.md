# Modifica ed eliminazione in tutto il gestionale (16/12/2026)

Ramo `modifica-ed-elimina`, da `integrazione`. Le voci e cosa le blocca sono nel
[censimento](edit-delete-audit-2026-12-16.md).

## Cosa c'è

- Le voci del censimento hanno `update` e `destroy` nell'API. Se altri dati usano la voce la risposta
  è un 409 `<area>.in_use`, e il messaggio (it, en, de) dice cosa la tiene e cosa fare al suo posto.
- Nelle pagine, Modifica ed Elimina stanno nel menu ⋯ della riga; la modifica riusa il form della
  creazione, con i campi che si possono cambiare. L'eliminazione chiede sempre conferma.
- I permessi sono quelli della creazione.

## Scelte da conoscere

- **Calendario di un'attività**: modificandolo, le lezioni future non registrate si rifanno fino al
  giorno dell'ultima che c'era; quelle passate o registrate restano. Quelle saltate si elencano.
- **Relazioni e rapporti**: si correggono ruolo, sezione, date e nota. Tipo e persone no: si elimina
  e si rifà. L'età minima e l'autorizzazione dei tutori valgono anche anticipando l'inizio.
- **Cariche**: cambiando persona o carica cambiano i ruoli del gestionale che dava. Una carica già
  comunicata al RUNTS non si elimina.
- **Pratiche**: spariscono dagli elenchi, la riga resta nel database.
- **Notifiche per email**: eliminare il testo personalizzato riporta a quello di sistema.
- **Campi con dati particolari**: i valori sono cifrati insieme, quindi basta che una persona ne abbia
  uno qualsiasi e nessun campo particolare si elimina.

## Verifiche

- Suite intera: 140 test unitari e 377 d'integrazione passati, 0 falliti, 1 ignorato. I test nuovi sono
  in `tests/it/edit_delete.rs`.
- clippy e fmt puliti, contratto OpenAPI uguale al file del web, svelte-check ed eslint 0 errori,
  traduzioni complete.
- Browser, solo sull'ente `esempio-sport` di un database a parte: una quarantina di prove fra modifiche,
  eliminazioni e blocchi. Schermate in `storage/screenshots/2026-12-16-modifica-elimina/` del worktree.
- Provate anche le pagine rimaste fuori al primo giro: relazioni fra organizzazioni, webhook, controlli,
  esportazioni salvate, informative, tipi di consenso, di socio, di documento e di attività, elenchi,
  singoli campi, pratiche. Un'esportazione salvata si modifica con «Apri» e poi «Aggiorna».
- Webhook (con il registro delle consegne), tipi di socio e relazioni fra organizzazioni hanno ora i
  test di modifica e di eliminazione riuscita.

## Da fare

- `ops/dev-db-edit-delete.sql` dà i permessi nuovi al database di sviluppo: serve un backup e l'ok di
  Luca. Senza, falliscono l'eliminazione di spazi, preventivi, modelli e codici di condotta, e la
  modifica di festività e chiusure. Serve anche su `gestionale_test`, già migrato, per i test.
- I centri di costo si modificano e si eliminano solo dall'API: nel web non c'è una pagina, nemmeno
  per crearli. Resta così: una pagina sarebbe una funzione nuova.

# Lavori della sera del 13/12/2026 (finiti il 14/12)

Quattro punti, fatti in ordine sul ramo `integrazione`, senza push. Le prove dal vivo sono state
fatte solo sugli enti `esempio-*`, e il tunnel ha usato un database di prova a parte. Sul
database di sviluppo `gestionale` non ho modificato nulla dell'ente reale.

## Commit

| Commit | Cosa |
|---|---|
| `6f1d909` | Scheda persona: il riepilogo `GET /persons/{id}/summary` e la sola sezione aperta |
| `407d7a2` | Formato di due file della revisione backend |
| `dc1f86b` | Calendario: nel mese si trascina su un altro giorno |
| `76055a3` | Prenotazioni: spostare col carnet o a quote divise (`booking.pass_invalid`, quote ridivise) |
| `70f44e4` | Schermata del trascinamento nel mese |
| `3aab3dd` | API: una chiave `gak_` non apre la sessione delle pagine |
| `2cfcf54` | Documenti: l'attestato emesso dalla scheda porta l'iscrizione vera; uno spazio nella finestra delle quote |
| (questo) | Resoconto, schermate, regola di lint nella finestra delle quote |

## 1. Scheda persona

All'apertura la pagina carica i dati di base e la sola sezione aperta. Le altre sezioni si
caricano quando si aprono, una volta sola.

Misure sulla persona «Segreteria» di esempio-sport (mediana di 5 aperture):

| Sezione | Richieste prima | Richieste dopo | Tempo prima | Tempo dopo |
|---|---|---|---|---|
| Panoramica | 39 | 13 | 1288 ms | 1162 ms |
| Pagamenti | 42 | 15 | 2327 ms | 1171 ms |
| Documenti | 38 | 11 | 2254 ms | 1146 ms |

Ho controllato anche:
- il giro di tutte le sezioni;
- che dopo un salvataggio si ricarichino solo riepilogo e panoramica;
- la pagina a 1440 px e a 390 px in tema scuro.

Test: `persons::riepilogo_della_scheda`.

## 2. Calendario e spostamenti

- **Vista mese.** La prenotazione si trascina su un altro giorno. Su un giorno passato compare in
  rosso «già passato» e non si apre nulla (schermata 26).
- **Carnet.** Spostando una prenotazione pagata col carnet si spostano anche gli ingressi. Se il
  carnet non vale per il nuovo spazio, giorno o numero di turni, lo spostamento è rifiutato
  (`booking.pass_invalid`).
- **Quote divise.** Se il prezzo cambia, la finestra mostra prima e dopo per ogni quota, anche per
  quella già pagata. Confermando, il prezzo si ridivide fra i partecipanti.

Le prove a schermo sono nel punto 4d.

## 3. Chiavi API e connettore MCP

- **Aree dei percorsi.** Nessuna delle 137 rotte diventate sotto-risorse ha cambiato area. Il test
  `aree_dei_percorsi` ora copre anche i percorsi nuovi.
- **Strumenti MCP.** Gli strumenti generici (`list_operations`, `describe_operation`,
  `call_operation`) leggono il contratto, quindi vedono già i percorsi nuovi.
- **`/v1` e documentazione.** `/v1` non è cambiato. La nota sulle sotto-risorse è in
  `docs/mcp-areas.md`.
- **Difetto corretto.** Ogni chiamata con una chiave `gak_` apriva una sessione: lasciava una riga
  in `sessions` e un cookie `sid`. Un client che conserva i cookie si vedeva rifiutare la chiamata
  successiva con «chiave e sessione insieme».
  - Correzione: con la chiave la sessione delle pagine non parte (`PageSession` in
    `src/routes/mod.rs`).
  - Test: `public_api::la_chiave_non_apre_sessioni`.

Prova dal vivo su esempio-sport, chiavi:
- La chiave in lettura legge `/v1/enrollments`, `/v1/offers`, `/persons`, il riepilogo della
  persona e le prenotazioni.
- La chiave in lettura riceve 403 sugli addebiti (area non concessa) e su una scrittura.
- La chiave in scrittura crea e cancella un recapito.
- Una chiave sbagliata o revocata riceve 401.

Prova dal vivo, MCP:
- Il flusso OAuth (registrazione, consenso con PKCE, token) funziona.
- `initialize`, `tools/list` e `search_persons` funzionano.
- `call_operation` funziona sui percorsi nuovi (riepilogo, sotto-risorsa `…/ending`).
- Con il consenso in sola lettura la scrittura è rifiutata; con lettura e scrittura passa.

Pulizia: ho revocato le chiavi e le autorizzazioni di prova e cancellato i recapiti creati.

## 4. Prove dal vivo

### 4a. Console superadmin

Al secondo tentativo il comando `operator-add` è passato. Prima ho fatto un backup del database
di sviluppo, verificato:
`~/backup/gestionale/gestionale-20261214-163844.dump`.

1. **Operatore di prova.** Ho creato «Operatore di prova», `prova.console@example.org`, con una
   password casuale che non è mai uscita da questa macchina; il file è stato cancellato a fine
   prova. L'operatore resta attivo nel database di sviluppo, ma nessuno ne conosce la password.
2. **Accesso con verifica in due passaggi.** Accesso da `/console/accesso`, poi la schermata della
   verifica in due passaggi con codice QR e chiave. Il codice generato dalla chiave attiva la
   verifica e mostra i codici di recupero.
3. **Enti.** L'elenco ha 7 righe. La scheda di esempio-sport mostra dati dell'ente, DPA e
   conteggi (schermata 34). Non ho aperto né modificato altri enti.
4. **Operatori.** L'elenco ha 2 righe, ognuna con la verifica attiva; l'operatore corrente è
   segnato «tu».
5. **Profilo (schermata 32).** Mostra dati, password, verifica attiva, 10 codici di recupero e
   le sessioni aperte. Ho cambiato il nome dell'operatore di prova per avere un'azione da
   registrare.
6. **Registro (schermata 33).** Riporta l'azione «Profilo modificato», con l'operatore, l'ora e
   l'indirizzo.

Le schermate non mostrano dati degli enti reali.

### 4b. Pagamento online, ricevuta e rimborso (provider finto)

Stripe non è configurato in sviluppo, quindi ho usato il provider finto.

1. **Prenotazione e pagamento.** Dal portale ho prenotato a pagamento lo spazio «Prova UX Tennis»
   (20 € a turno) e scelto il pagamento online. Il pagamento finto rimanda alla prenotazione con
   «Pagamento ricevuto», e la prenotazione risulta confermata.
2. **Ricevuta.** La ricevuta 2026/0011 è stata emessa, con la commissione registrata.
3. **Annullo dalla segreteria.** La segreteria ha annullato la prenotazione con l'interruttore
   «Poi rimborsa…». Si apre la finestra del rimborso.
4. **Rimborso.** Ho registrato il rimborso a bonifico dalla sezione Pagamenti della persona.
   L'incasso risulta «Stornato» e la nota di credito si è emessa da sola.

Difetto minore, non corretto: dopo l'annullo, la scheda della prenotazione non mostra più
l'incasso. Se la finestra del rimborso si chiude senza salvare, il rimborso si fa solo dalla
sezione Pagamenti della persona.

### 4c. Minore con due tutori

Ho aggiunto un secondo tutore, «Marco ProvaUX», a «Beatrice ProvaUX» di esempio-sport.

- **Regola «servono entrambi».**
  - Dal portale, il primo tutore prenota: lo spazio avvisa che serve anche l'altro genitore e la
    prenotazione resta «In attesa di conferma».
  - Marco riceve l'email «Serve la tua firma per Beatrice ProvaUX» (controllata in Mailpit).
  - In segreteria, la scheda della prenotazione mostra «Da firmare» con il pulsante «Firma Marco
    ProvaUX». Dopo la firma lo stato passa a «Firmato» e la prenotazione si conferma.
- **Regola «uno con dichiarazione».**
  - Con la dichiarazione spuntata, la prenotazione è subito confermata.
  - Senza dichiarazione il passo si ferma su «Obbligatorio».

### 4d. Carnet e quote a schermo

Su esempio-sport ho creato:
- due spazi a turni a pagamento: «Prova UX Tennis» a 20 € e «Prova UX Tennis coperto» a 30 €;
- un carnet di 5 ingressi valido sui due spazi, intestato a Marco.

Prove dalla finestra «Sposta» della segreteria:
- **Carnet verso il campo coperto, più caro (schermata 27).** Lo spostamento riesce, il prezzo
  non cambia e il pagamento resta «Pagata col carnet o l'abbonamento».
- **Carnet verso «Prova UX Campo», non coperto (schermata 28).** Lo spostamento è rifiutato con
  «Il carnet o l'abbonamento non vale per il nuovo spazio…» e la prenotazione resta com'era.
  - Il testo aggiunge il dettaglio in minuscolo, «il titolo non vale per questo spazio».
    Funziona, ma suona un po' ripetuto.
- **Quote divise, con una quota già pagata in contanti (schermata 29).**
  - La finestra mostra il cambio da 20 € a 30 € e ogni quota, prima e dopo.
  - Per la quota già pagata ricorda che la differenza si incassa o si rimborsa.
  - Confermando, il prezzo diventa 30 € e la quota pagata da 10 € passa a 15 € (resta da pagare).
  - Ho corretto lo spazio che mancava prima di «(già pagata…)».

### 4e. PDF da Gotenberg (container `pdf` del compose)

Ho scaricato dall'API questi documenti:
- la ricevuta 2026/0011;
- la nota di credito;
- la bozza di una fattura al «Comune di Prova» (2 × 30 € + IVA 22% = 73,20 €);
- un attestato di frequenza.

Sono tutti PDF validi:
- la ricevuta e la nota sono in PDF/A, prodotte da LibreOffice;
- la bozza e l'attestato sono prodotti da Chromium (schermata 30).

Il log di Gotenberg mostra le conversioni.

Fattura emessa: non è stata provata. L'entità di esempio non ha la partita IVA, quindi l'API
risponde correttamente `invoice.invalid`.

Verbale e stampe: non c'è un PDF del verbale. Al suo posto ho provato l'attestato.

**Difetto trovato e corretto (`2cfcf54`).** L'attestato di frequenza emesso dalla scheda della
persona stampava il corso d'esempio dell'anteprima dei modelli: «Corso di chitarra (Scuola di
musica) dal 15/09/2025». Lo faceva anche per chi era iscritto ad altro, e il documento ha un
codice di verifica pubblico.
- Ora l'attestato prende l'iscrizione in corso più recente della persona.
- Un modello che stampa l'iscrizione, per chi non ne ha una, viene rifiutato con
  `template.no_enrollment` (tradotto in it, en e de).
- I modelli di tipo attestato che non stampano l'iscrizione (come quello per i crediti
  scolastici) si emettono come prima.
- Test in `document_templates::versioni_anteprima_ed_emissione`.
- Gli attestati emessi così prima di questa correzione vanno ricontrollati: nel database di
  sviluppo c'è solo quello della prova di oggi.

### 4f. Tunnel Cloudflare (trycloudflare, senza account)

1. **Istanza separata.** Ho creato un'istanza a parte:
   - il database `gestionale_tunnel`, con le migrazioni e il solo seeder `examples` (nessun ente
     in comune con `gestionale`);
   - l'API su 3120 e le pagine su 5190, senza worker né scheduler.
2. **Tunnel.** Il tunnel rapido puntava a 5190, mai a 5180, 3110 o `gestionale`.
3. **Prova dall'esterno, in HTTPS.**
   - La pagina di accesso e «Prenota uno spazio» di esempio-sport rispondono 200 (schermata 31).
   - `/api/public/offers` restituisce le offerte del database di prova.
   - Non ho fatto accessi con password attraverso il tunnel.
4. **Spegnimento.** Ho spento tunnel, API e pagine. Il vecchio indirizzo risponde 530. Poi ho
   eliminato il database `gestionale_tunnel`.

Il tunnel cloudflared del vecchio progetto non è stato toccato.

## Verifiche finali

- `cargo fmt`, `clippy -D warnings` e contratto OpenAPI rigenerato (cambiano solo le descrizioni
  dei 400 dei documenti emessi). `npm run gen:api` è stato eseguito.
- Web:
  - `npm run check`: 0 errori;
  - `eslint` e `prettier`: puliti;
  - `check:i18n`: nessuna chiave mancante;
  - test unitari: 52 su 52.
- Suite completa: 125 test della libreria e 341 d'integrazione verdi (1 ignorato).

## Dati di prova lasciati su esempio-sport

Su esempio-sport restano i dati creati per le prove:
- spazi: «Prova UX Tennis», «Prova UX Tennis coperto»;
- persona e tutore: «Marco ProvaUX», secondo tutore di Beatrice;
- offerta: «Prova UX Carnet tennis», con il suo carnet;
- prenotazioni di prova, già annullate o in date di dicembre;
- una bozza di fattura;
- due attestati.

Sono dati d'esempio e si possono togliere ricreando gli enti `esempio-*`.

## Note

La macchina si è riavviata durante il lavoro: database, Gotenberg e ambiente di sviluppo sono
ripartiti. Le schermate di 4b e 4c erano nella cartella temporanea e sono andate perse. Le prove
di 4b e 4c restano documentate qui, ma senza le loro schermate.

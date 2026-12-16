# Verifica completa del gestionale (notte del 16/12/2026)

Prove su un database a parte con dati inventati (`esempio-sport`, `esempio-banda`,
`esempio-oratorio`). Il database `gestionale` non è stato toccato. Nessuna migrazione nuova.

**Prima di riaprire il gestionale in sviluppo: riavviare `ops/dev.sh`.** Le pagine del portale usano
quattro indirizzi nuovi dell'API, che il programma rimasto acceso non conosce.

## Esito

Il gestionale funziona. Trovato un solo blocco vero, la pagina Promemoria, corretto. Le chiamate
ripetute c'erano, nel backend e nel portale: tolte le più pesanti. Ogni pagina si raggiunge da un
menu, un pulsante o un link.

## Corretto

| Cosa | Prima | Ora |
|---|---|---|
| Impostazioni → Promemoria con due avvisi uguali | la pagina non si apriva | si apre |
| `ops/demo.mjs` | fermo a un contratto vecchio | di nuovo utilizzabile |
| Incassi per sezione | «-0,00 €» | «0,00 €» |
| Etichette QR senza beni | pagina bianca col pulsante Stampa | messaggio, niente Stampa |
| Nuovo piano rate, finestra Nuovo organo | menu a scelta fuori dal suo spazio | dentro i bordi |
| Prenotazione allo sportello | pulsante dentro la card, spento senza dire perché | Annulla e Prenota in fondo, e dice cosa manca |
| Doppioni, Ingresso | percorso ripetuto sopra le schede del menu | solo le schede |
| Organi, Tessere, Fatture, Giri di inventario | pulsanti «Nuovo» diversi fra loro | stessa icona, stesso stile, il principale a destra |
| Sezioni delle impostazioni, da telefono | spiegazione stretta in una colonna accanto al pulsante | a tutta larghezza, pulsante sotto |
| Test dell'invio di una fattura per email | falliva quando i test giravano tutti insieme, per una connessione al servizio PDF condivisa fra loro | passa |
| Widget delle attività | «· Da 120,00 €» senza data | «Da 120,00 €» |

## Velocità

Circa 690 letture dell'API, sugli stessi dati, prima e dopo:

| | Query prima | Query dopo |
|---|---|---|
| Totale | 11.292 | 10.143 |
| Controlli sulle persone | 483 | 22 |
| Registro di una persona | 56 | 17 |
| Giorni liberi di uno spazio | 47 | 17 |
| Movimenti di banca | 34 | 16 |
| Elenchi | 28 | 12 |

Il tempo mediano di una risposta passa da 30 a 25 ms. Le risposte sono state confrontate: uguali.

Nel portale la home passa da 27 a 10 chiamate e l'agenda da 17 a 7. I test controllano che una
famiglia veda solo le sue persone.

Resta: `/notifications` è chiesta due volte in Comunicazioni; la scheda di un'offerta fa 23 chiamate
e quella di un'organizzazione 18, tutte diverse. Le rotte nuove del portale girano ancora sui figli
dentro la stessa richiesta: per una famiglia sono poche persone.

## Provato

- **Pagine**: 372 aperte seguendo i link su tre enti, 118 da telefono, 130 col tema scuro. Aperte a
  mano altre 21 che i link non raggiungono (API, import, widget, rete, domini, webhook, unione di due
  schede…).
- **Flussi, cliccando**: persona nuova e modificata, gruppo, iscrizione, incasso con ricevuta, bozza
  di fattura, preventivo, pratica, incarico, infortunio, registro di una lezione, cosa da fare, bene
  e giro di inventario, avviso a 47 destinatari (email finte, nel Mailpit locale), prenotazione allo
  sportello, PDF del rendiconto, esportazione Excel. Dal portale: iscrizione di un figlio, pagamento
  di prova, prenotazione.
- **Test**: backend, due giri completi su un database pulito: 134 unitari e 355 d'integrazione
  passati, 1 saltato (richiede l'estrazione da CiviCRM). Formato, clippy e contratto OpenAPI a posto.
  Web: tipi, lint, traduzioni (it, en, de), 54 test, build.

**Non provato**: Stripe e PayPal veri, i QR con una fotocamera, il funzionamento senza rete, la
console della piattaforma, il dettaglio di un movimento di banca, la conferma dell'unione di due persone, i test
del browser in `web/e2e`. Le finestre di ammissione di un socio e di nuovo organo sono state solo aperte.

## Pulizia

Tolti dal repository, e recuperabili da git: 52 schermate vecchie (9,5 MB), 5 piani di lavoro già
eseguiti, 183 testi che nessuna pagina usa, in tre lingue.

## Deciso con Luca (16/12/2026, mattina)

1. **Solleciti alle organizzazioni**: no, restano solo per le persone.
2. **Script già usati in `ops/` e `docs/mockup`**: tolti. Si ritrovano in git, per esempio
   `git show 49e40c4:ops/banda-sona/consensi.sql`. I tre segnati «da applicare» non servivano più: le
   migrazioni `0017`, `0018` e `0019` risultano registrate in `gestionale`.
3. **Rami**: tolti i 17 rami già uniti e le cartelle `-associazioni`, `-backend`,
   `-documenti`, `-movimenti` e `-stile`.
4. **Database di prova**: tolti tutti; `gestionale_test` è stato ricreato vuoto.
5. **Disco**: a riempirlo erano le compilazioni di Rust nei volumi Docker (141 GB). Tolte quelle dei
   rami finiti e quelle vecchie; `ops/dev.sh` ora toglie a ogni avvio quelle ferme da più di 2 giorni.

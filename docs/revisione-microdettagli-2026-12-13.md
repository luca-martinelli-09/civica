# Revisione dei microdettagli — notte fra il 12 e il 13 dicembre 2026

Prove e schermate solo sull'ente `esempio-sport`. Su `banda-sona` nessuna prova. Tutto è in
commit piccoli su `integrazione`, senza push.

## Cosa è cambiato

### Prenotazione (pubblica, widget, portale)

- **Flusso a passi** (spunto Airbnb, solo negli schemi):
  - i passi sono Quando, Chi partecipa, I tuoi dati e Riepilogo;
  - c'è una barra di avanzamento con «Passo n di N», «Indietro» e «Continua»;
  - il passo sta nell'URL (`?passo=`), quindi Indietro del browser e il ricaricamento funzionano;
  - i dati inseriti restano in `sessionStorage` e si cancellano dopo la prenotazione;
  - gli errori compaiono sotto il campo e un errore dell'API riporta al passo giusto.
- **Riepilogo:**
  - accanto al modulo quando c'è posto (pagina pubblica sul computer);
  - altrimenti in una barra fissa in basso, col totale e un solo pulsante;
  - nel portale la barra sta allineata al contenuto.
- **Bug trovato a schermo e corretto:** «Continua» cambiava l'URL ma non il passo, perché `pushState` non aggiorna `page.url`. Ora il passo viaggia in `page.state`.
- **Campo numerico** − valore +:
  - un componente unico in `ui/number-field`, con un solo bordo e l'anello di focus su tutto il campo;
  - i bottoni si spengono ai limiti, le frecce su e giù cambiano il valore, l'area di tocco è di 44 px;
  - sostituisce persone, biglietti, posti, quantità, rate, giorni e turni in tutta l'app; gli importi in euro restano campi normali;
  - è largo al massimo 11rem.
- **Calendario e orari:**
  - giorno accanto agli orari, puntini di disponibilità, oggi segnato;
  - orari in fasce Mattina, Pomeriggio e Sera, con gli orari pieni visibili ma spenti;
  - l'etichetta del calendario è tradotta (era «Event»).
- **«Chi»:**
  - un solo percorso, con persona per persona;
  - niente più «giocatori» in it, en e de;
  - l'aiuto sui soci compare solo con più di una persona.
- **Errori e quote:**
  - una tessera sbagliata dà un messaggio chiaro (nuovo codice `booking.member_not_found`);
  - niente «pagata» accanto a chi non ha una quota.

### Portale famiglie

- **Pagamenti:**
  - un incasso che copriva più figli compariva più volte, con un errore Svelte in console; ora compare una volta, con chi ha pagato.
- **Card delle prenotazioni:**
  - il nome sta su una riga sua, quindi niente più «·» a fine riga.
- **Dettaglio iscrizione:**
  - le prossime lezioni erano in ordine inverso; ora vanno dalla prima e mostrano il giorno della settimana.

### Area staff

- **Barra dei filtri sul telefono:**
  - «Filtro» ed «Esporta…» stanno sulla stessa riga (prima occupavano una riga ciascuno).
- **Tabelle:**
  - le intestazioni ordinabili hanno lo stesso corpo e colore delle altre.
- **Sezioni:**
  - le azioni vanno a capo invece di uscire dallo schermo (in tedesco, a 390 px, nel dettaglio prenotazione).
- **Menu sul telefono:**
  - il pulsante del menu misura 44 px.
- **Elenchi a scelta vuoti:**
  - mostrano «Scegli…» invece di un riquadro bianco.
- **Storico della prenotazione:**
  - il metodo di pagamento è tradotto (si vedeva «on_site»).
- **Iscrizioni senza orario:**
  - i giorni sono scritti per esteso («martedì», non «mar»).
- **Libro soci:**
  - le domande di ammissione vuote dicono «Nessuna domanda da decidere.», così la sezione non sembra il titolo della tabella dei soci.

## Cosa è verificato

- **Giro automatico su 80 pagine** (staff, portale e dettagli), a 1440 px chiaro, 390 px scuro, in inglese e in tedesco. Ho controllato:
  - chiavi di traduzione a vista;
  - «undefined» e «NaN»;
  - separatori vuoti;
  - scroll orizzontale;
  - bottoni senza nome;
  - errori in console e risposte 4xx/5xx.

  Dopo le correzioni resta un solo tipo di segnalazione, le aree di tocco sotto i 44 px (vedi sotto).
- **A schermo:**
  - prenotazione pubblica gratuita fino alla conferma;
  - prenotazione a pagamento fino a «Prenota e paga» (390 scuro);
  - lista d'attesa in tedesco;
  - campo con orari nel portale;
  - ricaricamento sul passo «dati» (i dati restano);
  - Indietro del browser;
  - campi obbligatori vuoti (errore sotto il campo, focus sul primo);
  - campo numerico che riporta il valore nei limiti;
  - le pagine principali di staff e portale, a 390 scuro e 1440 chiaro.
- **Conferme prima di eliminare:** le 18 azioni segnalate passano tutte da una finestra di conferma (menu di riga, finestra propria o `ConfirmDialog`). Il logo in «Identità visiva» si toglie solo salvando il modulo.
- **Test:**
  - web: `npm run check`, eslint, prettier, `check:i18n` e 32 test unitari;
  - Rust: i 23 test delle prenotazioni, più la suite completa: 331 passati, 0 falliti.

## Cosa non è verificato

- **Console superadmin:** manca un operatore di prova utilizzabile e la creazione mi era stata negata, quindi l'ho controllata solo nel codice.
- **Widget in un iframe:** la barra in basso sta in fondo al contenuto, non fissa.
- **Pagamento online** completato dal nuovo flusso a passi: l'ho provato fino al bottone, non fino a Stripe finto.
- **Campo numerico:** non l'ho guardato uno per uno in tutte le circa 30 sostituzioni; l'ho visto nella prenotazione (staff e pubblica).
- **Contrasto in scuro:** controllato a occhio, non misurato.

## Decisioni che restano a te

1. **Aree di tocco nell'area staff su telefono.** I bottoni piccoli (`size="sm"`, 32 px) sono la scelta del sistema. 44 px è il livello AAA; il minimo AA è 24 px. Le strade sono due:
   - alzarli solo sugli schermi touch (`pointer: coarse`), una regola globale e reversibile;
   - lasciarli così.

   Non l'ho fatto perché cambia la densità di tutte le tabelle.
2. **Ospiti, tutori e consensi nella prenotazione.** La prenotazione non ha tutori né consensi, né nell'API né nelle pagine, quindi il passo «I tuoi dati» chiede solo recapiti e risposte del modulo. Aggiungerli richiede il backend.
3. **Pagina pubblica più larga.** Ora è `5xl`, prima era `2xl`, per avere il riepilogo accanto. Il portale resta stretto e usa la barra in basso anche sul computer.
4. **Formati delle date misti.** La stessa scheda usa a volte «12 dic 2026» e a volte «12/12/26», ad esempio nel dettaglio iscrizione del portale e nella scheda persona. Va scelta una regola per `docs/convenzioni-interfaccia.md`.
5. **«Saldi al 31 dic 2026»** in Prima nota mostra la data di fine anno anche a metà dicembre. Va deciso se mostrare «a oggi».
6. **Una vecchia quota di prova** ha la descrizione «… 29/12/2026 00:00». Il codice di oggi non mette più l'ora nelle giornate intere; il dato si può correggere a mano oppure lasciare.

## Schermate

In `docs/screenshot/2026-12-13/`:

- `01-prenota-pubblica-quando-1440.png`
- `02-prenota-pubblica-chi-campo-numerico-1440.png`
- `03-prenota-pubblica-riepilogo-390-scuro.png`
- `04-portale-prenota-calendario-orari-1440.png`
- `05-portale-home-1440.png`
- `06-staff-prenotazioni-filtri-390-scuro.png`
- `07-portale-pagamenti-390-scuro.png`
- `08-staff-prenotazione-campo-numerico-1440.png`
- `09-staff-anagrafica-intestazioni-1440.png`

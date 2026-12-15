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

## Esito delle decisioni (13 dicembre, mattina)

1. **Aree di tocco nell'area staff:** restano a 32 px, come deciso.
2. **Tutori e consensi nella prenotazione:** fatti, backend e pagine.
   - La regola delle firme è dello spazio (`booking_rules.guardian_signature_rule`: «basta uno», «uno con dichiarazione», «servono entrambi»), ereditata dallo spazio padre; si sceglie in «Prenotabilità». Di base è «basta uno».
   - Dal portale, per un minore della propria famiglia, chi prenota deve poter firmare (`booking.guardian_required`), dare i consensi obbligatori mancanti dell'ente (`booking.consent_required`) e, se serve, la dichiarazione (`booking.declaration_required`). Il passo «Altre informazioni» compare solo se c'è qualcosa da chiedere.
   - Con «servono entrambi» la prenotazione resta in attesa e l'altro tutore riceve l'email `booking-signature-needed`; la segreteria firma dalla scheda della prenotazione (nuova scheda «Firme dei tutori e consensi»).
   - La prenotazione pubblica resta solo per adulti: aprirla ai minori permetterebbe a chiunque di legarsi come tutore a persone trovate per nome.
   - Correzione dopo la prova a schermo: chi ha anche la segreteria e prenota per un figlio suo veniva trattato come sportello, quindi il server ignorava firma e consensi che il portale chiedeva. Ora vale la stessa regola degli altri genitori (con test).
   - Migrazione `0080_firme_delle_prenotazioni` (solo il vincolo di `guardian_signature`) applicata anche a `gestionale`, dopo un backup verificato (`~/backup/gestionale/gestionale-20261213-091322.dump`, 2283 voci). Ritorno: `ops/annulla/0080-firme-prenotazioni.sql`.
3. **Pagina pubblica più larga:** resta `5xl`.
4. **Date:** un solo formato, con le funzioni di `web/src/lib/format.ts` (regola in `docs/convenzioni-interfaccia.md`): «12 dic 2026», «12 Dec 2026», «12. Dez. 2026»; con l'ora «12 dic 2026, 18:05» (in inglese «6:05 PM»). Restano col formato `gg/mm/aaaa` i testi scritti dal server: email, PDF, esportazioni, descrizioni di quote e prestiti (`asset_loans.rs`, `deceased.rs`, `public_bookings.rs`, `booking_flow.rs`).
5. **Saldi in Prima nota:** ora a oggi («Saldi al 13 dic 2026»); per un anno passato restano al 31 dicembre.
6. **La vecchia quota di prova** con «… 29/12/2026 00:00» resta com'è: è un dato di prova.

### Verificato dopo le decisioni

- Date: giro di circa 80 pagine in it/en/de, a 390 e 1440, chiaro e scuro, senza errori in console.
- Prenotazione di un minore dal portale su `esempio-sport`, con un regolamento obbligatorio di prova pubblicato apposta: il passo del consenso compare, senza la spunta non si va avanti, e alla fine firma (canale `online`) e consenso sono salvati. Provato in it 1440 chiaro, de 390 scuro, en 1440 chiaro.
- La scheda staff della prenotazione mostra firme e consensi mancanti.
- Test completi (332 d'integrazione e 124 unitari, nessun errore), controlli del web (tipi, eslint, prettier, traduzioni, 37 test unitari), clippy, contratto OpenAPI identico.

### Non verificato dopo le decisioni

- A schermo: le regole «uno con dichiarazione» e «servono entrambi», la firma dalla scheda staff e l'email all'altro tutore (coperti dai test, non provati nel browser: negli esempi non c'è un secondo tutore).
- Non controllati: i partecipanti minori aggiunti col numero di tessera (altre famiglie) e l'età del consenso autonomo del minore.
- Su `banda-sona` nessuna prenotazione di minori è toccata, perché la regola vale per le nuove prenotazioni. Chi oggi prenota per un minore senza «può firmare» ora riceve un rifiuto.

## Schermate

In `docs/screenshot/2026-12-13/` (tolte il 16/12/2026, si ritrovano in git con `git show 6505c9e:docs/screenshot/…`):

- `01-prenota-pubblica-quando-1440.png`
- `02-prenota-pubblica-chi-campo-numerico-1440.png`
- `03-prenota-pubblica-riepilogo-390-scuro.png`
- `04-portale-prenota-calendario-orari-1440.png`
- `05-portale-home-1440.png`
- `06-staff-prenotazioni-filtri-390-scuro.png`
- `07-portale-pagamenti-390-scuro.png`
- `08-staff-prenotazione-campo-numerico-1440.png`
- `09-staff-anagrafica-intestazioni-1440.png`
- `10-portale-prenota-minore-consenso-1440.png`
- `11-portale-prenota-minore-consenso-390-scuro-de.png`

# Convenzioni dell'interfaccia

Come si comportano le pagine del gestionale (`web/`). Ogni pagina usa gli stessi componenti per le
stesse cose: chi aggiunge una pagina parte da qui, e chi trova una pagina che fa diversamente la
riporta a queste regole. I componenti stanno in `web/src/lib/components/app/`.

Fuori da queste regole: le pagine pubbliche e del cittadino (prenotazione, portale, tessera,
verifica, widget, trasparenza, accesso e registrazione), l'ingresso dei volontari e la console
della piattaforma, che hanno un'impaginazione propria. Il portale delle famiglie è descritto in
`docs/portale-struttura.md`.

## Pagine

| Cosa | Come |
|---|---|
| Testata | `PageHeader` (titolo, conteggio, descrizione, azioni a destra). Su dettaglio, modifica, creazione e sotto-pagine: `crumbs` con i nomi veri degli oggetti, mai un tasto «indietro»; la pagina corrente nel percorso è attenuata e il percorso ha il suo respiro sopra il titolo. Sul telefono il percorso mostra solo il genitore. Ogni pagina del back-office ha la sua testata (`PageHeader` o `party-header`), mai un `<h1>` fatto a mano. |
| Testata sticky | Nel back-office la testata resta in cima scorrendo, in un solo blocco a tutta larghezza (bordo sotto, sfondo velato): le schede della voce del menu (`SectionTabs`, le disegna `PageHeader`, non il layout), il percorso, titolo e azioni, e sotto lo snippet `toolbar` per le schede o i comandi della pagina (sezioni con `PageSections`, Costruttore/Richiesta della query). Staccata si compatta: titolo piccolo, niente descrizione; sul telefono resta una riga sola, titolo e azioni (che scorrono di lato), senza schede né percorso. Si compatta solo se la pagina ha da scorrere più dell'altezza della testata, e senza transizioni. Le azioni di un modulo restano nella barra in fondo, non si ripetono in testata. Nei moduli (`FormLayout`, `narrow`) il contenuto della testata è largo 920 px, la fascia no. Una pagina che ha una voce del menu con più schede deve usare `PageHeader`, altrimenti le schede non compaiono. Il portale usa `PageHeader` senza sticky. |
| Schede di un oggetto | Testata e sezioni comuni: per persona e organizzazione `party/party-header.svelte` e `party/party-tabs.svelte` (sezione nell'URL, `?sezione=`). A tutta larghezza. I campi personalizzati non hanno una sezione: ogni gruppo è una card della Panoramica, dopo le tre principali, con «Modifica» nell'intestazione. Un oggetto con una pagina sua (iscrizione, offerta, gruppo) si apre anche cliccando la riga (`DataTable` `href`). |
| Moduli | `FormPage` (titolo, percorso, invio, errori, guardia delle modifiche non salvate) o `FormLayout` + `FormSection` + `FormActions` se il modulo ha una logica d'invio propria. Centrati, max 920 px; una card per sezione col titolo dentro; due colonne da tablet, una sul telefono; Annulla/Salva nella barra fissa in fondo, senza bordo sopra i pulsanti (vale per ogni gruppo di pulsanti); azioni secondarie (Elimina…) nello snippet `extra`. |
| Dopo il salvataggio | **Modifica** (`FormPage` senza `cancelHref`): si resta sulla pagina. Toast «Modifiche salvate», dati ricaricati e pagina ridisegnata da quelli (`redrawForm`, `lib/form-view.svelte.ts`); senza modifiche Annulla e Salva sono spenti, con «Nessuna modifica da salvare» accanto; Annulla torna all'ultima versione salvata, non cambia pagina. **Creazione** (con `cancelHref`, dove porta Annulla): salvato, si va alla pagina del nuovo oggetto (scheda, o la sua modifica se non ha una scheda) con `goto(…, { replaceState: true })`, così Indietro non riporta al modulo vuoto; solo un oggetto senza pagina sua torna all'elenco (`doneHref`). Fanno eccezione le creazioni che mostrano un segreto una volta sola (chiave dell'API, webhook). I dialoghi (`FormDialog`) si chiudono dopo il salvataggio. |
| Modifiche non salvate | `FormPage` le riconosce dallo stato del modulo, `value` (fotografia con `lib/dirty.ts`: conta anche una scelta fatta in un menu, e rimettere il valore di prima toglie la modifica). Uscendo dalla pagina con modifiche chiede prima (`UnsavedGuard`; chiudendo o ricaricando la scheda chiede il browser); dopo il salvataggio o con Annulla non chiede. Ogni `FormPage` passa `value`. |
| Interruttori | `SwitchField` (etichetta, descrizione, interruttore a sinistra). |
| Dialoghi con un modulo | `FormDialog`: Annulla a sinistra, conferma a destra, attesa con spinner, errore tradotto, toast «Salvato/Fatto». |

## Card e disposizione

| Cosa | Come |
|---|---|
| Contenitore | Dati etichetta–valore, moduli, riepiloghi e feed cronologici stanno in una card bianca (`PageSection`, o `Card` per gli oggetti a sé): stesso raggio, bordo leggero e padding ovunque. **Le tabelle no**: stanno fuori, direttamente sulla pagina, con titolo, conteggio e azioni sopra (`PageSection bare`); la tabella ha già il suo bordo. |
| Intestazione della card | Titolo, conteggio o badge, e l'azione della card a destra (es. «Aggiungi recapito» nella card Recapiti), mai un pulsante sciolto sotto o accanto a un'altra card. |
| Dati | Coppie etichetta e valore allineate (`DescList`), un valore vuoto è «—». |
| Larghezza | Sezioni ed elenchi prendono tutta la larghezza del contenuto, una sotto l'altra; niente `max-w-*` né colonne a metà con il vuoto accanto. La larghezza ridotta è solo dei moduli (920 px) e dei dialoghi. |
| Griglia | Schede e dettagli: card affiancate della stessa altezza in una riga (`grid md:grid-cols-2 xl:grid-cols-3`), oppure 2/3 + 1/3 (elenco principale e storico/laterale). Niente card isolate a mezza larghezza con il vuoto accanto. Da 2000 px la pagina non si allarga oltre il contenitore. |
| Riassunto | Una sezione «Panoramica» mostra i dati di testa e, sotto, riquadri cliccabili verso le altre sezioni (stato, saldo, iscrizioni, prossimi impegni), non pagina vuota. |
| Stato vuoto in una sezione | Compatto: una riga col testo e l'azione (`EmptyState` lo fa da sé dentro `PageSection`, anche `bare`, o con `compact`). La variante grande, col riquadro, solo per l'elenco principale di una pagina. |

## Pulsanti

| Variante | Quando |
|---|---|
| Primario (`default`, pieno blu) | Al più **uno per vista**: l'azione principale della pagina («Nuovo …» nella testata di un elenco, «Salva» in un modulo, la conferma di un dialogo). In una scheda a sezioni, al più uno per sezione, nella card principale. |
| Secondario (`outline`) | Le altre azioni visibili: «Aggiungi …» nelle intestazioni delle card, Esporta, Modifica nella testata. |
| Ghost / link | Annulla, azioni terziarie, «Cancella filtri». Le azioni di una riga stanno nel menu ⋯. |
| Distruttivo (`destructive`) | Solo nei menu e nei dialoghi di conferma, mai fisso in pagina. |
| Stato vuoto | Stessa variante del pulsante equivalente in testata; se in testata c'è già il primario, il vuoto usa `outline`. |
| Disabilitato | Dice perché (tooltip o testo accanto), oppure il pulsante non c'è. Un «Salva» senza modifiche è spento nei moduli di modifica, con «Nessuna modifica da salvare» accanto; nei moduli di creazione resta attivo. |
| Etichette | Verbo + oggetto, lo stesso verbo per la stessa azione: «Nuovo/Nuova …» crea un oggetto, «Aggiungi …» collega qualcosa a ciò che si sta guardando, «Registra …» per pagamenti e contatti. |

## Elenchi

| Cosa | Come |
|---|---|
| Righe di dati | `DataTable` (`MoneyTable` per i movimenti di denaro): colonne, card sul telefono, righe espandibili (`details`), totali. Nelle schede in una `PageSection bare`, mai in una card. Ordine dalle intestazioni delle colonne (`Column.sort` per l'API, `value` per le righe già caricate; `?ordine=campo` o `-campo`; sul telefono la riga «Ordina per»), mai un campo «Ordine» fra i filtri. Fanno eccezione i feed cronologici (registro modifiche, storico, contatti), le etichette da stampare e gli editor di righe. |
| Azioni di una riga | `RowMenu` (⋯). Al più una azione visibile, se è quella che sblocca la riga (Firma, Approva…). Un menu senza voci non si mostra (`RowMenu` senza azioni non disegna il ⋯). Un'azione che su quella riga non si può fare resta, spenta, col motivo sotto (`BlockedItem`: «Annulla addebito · Si annulla dalla prenotazione»), mai un menu di solo testo. Le righe annullate (addebiti, incassi) sono nascoste finché non si accende «Mostra annullati» (nell'URL). |
| Riordinare | `SortableList`: si trascina la maniglia (mouse e dito) o, con la maniglia a fuoco, freccia su/giù, con l'annuncio della nuova posizione. Mai frecce «Sposta su/giù». Unica eccezione per ora: le righe di un `DataTable` (periodi degli spazi), con «Sposta su/giù» nel ⋯. |
| Azioni su più righe | Selezione del `DataTable` + `SelectionBar`. Negli elenchi a pagine: `DataTable paged` (la casella dell'intestazione tocca solo la pagina) e `SelectionBar total onall`, che offre «Seleziona tutti i N» sui filtrati di tutte le pagine (`allPages` di `lib/filters.ts`); la selezione riparte quando cambiano i filtri. Esportazioni e stampe prendono i filtri, mai la pagina. |
| Filtri e ricerca | `FilterBar` sopra l'elenco: ricerca, pulsante «Filtro» sempre presente, chip rimovibili, «Cancella filtri»; stato nell'URL (`lib/filters.ts`). Tipo e stato sono campi del Filtro, non schede né segmenti (eccezione: una vista quotidiana come Scadute/In arrivo). Ogni campo ha `icon` e, se sono tanti, `group`; i sì/no (`bool`) diventano interruttori in fondo al pannello. Si aggiunge un filtro solo da «Filtro»; un filtro attivo è un chip che si modifica sul posto (l'editor si apre ancorato al chip) e si toglie con ×, a meno che sia obbligatorio (`fixed`, es. il Periodo della prima nota, con un valore predefinito). La barra sta subito sotto la testata, senza il vuoto di una sezione. Un filtro che riduce un elenco paginato va nell'API, con un test. Niente viste salvate. Le azioni che non filtrano (Nuovo, Esporta) vanno nello snippet `actions`. |
| Elenco vuoto | `EmptyState` (o la prop `empty` di `DataTable`): vuoto vero con l'azione «Nuovo…» se permessa; con i filtri attivi la variante «Nessun risultato» con «Cancella filtri». Mai un paragrafo «Nessun …» fatto a mano. |
| Pagine | `Pagination` sotto gli elenchi paginati dell'API: «1–25 di 131», righe per pagina 25/50/100 (`?pagina=`, `?righe=`, all'API con `pageParams`). Ogni elenco che può superare ~50 righe è paginato dall'API, con filtri e ordine nell'API; «Seleziona tutti i N» e le esportazioni prendono tutti i filtrati, non la pagina. «Carica altri» solo per i feed a cursore. |

## Azioni ed esiti

| Cosa | Come |
|---|---|
| Azioni distruttive o che chiudono qualcosa | Sempre una conferma: `RowMenu` con `remove`, `ConfirmDialog` o `FormDialog destructive`. Vale anche per terminare una relazione, revocare un ruolo, togliere una foto. Mai `confirm()` del browser. |
| Esito | Toast di `FormDialog`/`FormPage`. Un'azione a un clic il cui effetto si vede subito (un interruttore) non dà toast; le altre sì (`toast()` da `lib/toast.svelte.ts`). |
| Errori dell'API | `ErrorAlert` con il messaggio tradotto (`ApiError.message`), vicino a ciò che è fallito; nei moduli `formError` e gli errori sotto il campo (`lib/field-errors.ts`). Mai un `catch` che svuota lo stato in silenzio: un 403 atteso si distingue e si dice. Il toast non porta errori. |
| Avvisi che non bloccano | Correggere o togliere qualcosa che ha conseguenze altrove non si rifiuta: la conferma le dice prima (`MovementImpact` per i movimenti) e l'esito le ripete. Un documento fiscale emesso (ricevuta, fattura) non cambia mai con il movimento: l'avviso dice che si riemette o si storna a parte. Si blocca solo ciò che romperebbe i conti (un rimborso più alto dell'incasso). |
| Collegamenti che si sciolgono da soli | Un movimento abbinato a una riga della banca che cambia importo, data, conto o metodo, o che si toglie, si scollega da sé: la conferma lo annuncia, il toast (o la nota della riga nelle azioni in blocco) dice da quale riga, e la riga torna da abbinare. Per scollegare a mano c'è «Scollega» nel ⋯ della riga abbinata e sulla sua pagina in Banca. |
| Azioni in blocco | `BulkDialog`: prima il riepilogo (quante righe, quante saltate e perché, e con `notes` cosa succederà: abbinati che si scollegano, documenti che restano, addebiti che tornano da pagare), poi il valore da dare (`input`), poi l'esito riga per riga. |
| Attesa | Il pulsante che aspetta mostra lo `Spinner` e si disabilita; una card che carica dal browser mostra `Skeleton`. |

## Formati

| Cosa | Come |
|---|---|
| Importi | `money(cents)` da `lib/revenue.ts`. |
| Date e orari | `lib/format.ts`, un solo formato del giorno in tutta l'app: `date` (it «11 dic 2026», en «11 Dec 2026», de «11. Dez. 2026», spazi indivisibili, in tabelle e testi), `dateTime` (lo stesso giorno + «, 09:45»), `time` (09:45), `weekdayDate` (agende: «lunedì 11 dicembre»); la prenotazione ha `bookingWhen` (`lib/booking.ts`). Mai un `toLocaleDateString`/`Intl.DateTimeFormat` nella pagina per un giorno o un istante; restano nella pagina solo i giorni della settimana, i mesi («dicembre 2026»), le intestazioni dei calendari e i formati macchina (`'sv'`, cioè `today()`). |
| Numeri | `number(n, cifre)` da `lib/format.ts`. |
| Conteggi da scrivere | `NumberField` (`ui/number-field`: −, valore, +) per quantità, posti, persone, turni, giorni e numeri di rate. Restano `Input` gli importi, le percentuali, le età, i mesi, le durate in minuti o ore, i giorni del mese e i numeri che sono codici (tessera). |
| Testi | Sempre dai messaggi (`web/messages/*.json`, it/en/de). |

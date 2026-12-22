# Struttura del portale delle famiglie

Il portale (`web/src/routes/portale/`) è l'area personale di soci e famiglie: chi accede vede sé e
i minori di cui è tutore (`/portal/family`). Si usa soprattutto dal telefono: questa pagina fissa
come è fatto, perché resti coerente con il gestionale (carta, card bianche, stessi componenti)
senza diventarne una copia da scrivania.

## Regole

- **Telefono prima di tutto.** Una colonna sul telefono; sul computer le pagine del portale usano
  fino a 1152 px (`wide` nel `load`: griglie a due o tre colonne), i moduli a passi e le schede
  restano a 48 rem. Ogni cosa che si tocca è alta almeno 44 px (`min-h-11`), pulsanti principali a
  tutta larghezza sul telefono.
- **Un colore per persona.** Avatar, puntini del calendario e legenda usano lo stesso colore per
  ogni persona della famiglia (`people.ts`, dai colori `--chart-*` di `layout.css`, nell'ordine di
  `/portal/family`).
- **Testi semplici.** Frasi brevi, verbo + oggetto («Paga 120 €», «Iscrivi a un corso»), niente
  gergo della segreteria (addebito, rata → «da pagare», «scade il»).
- **Stessi mattoni del gestionale.** Card bianche (`PageSection`), `EmptyState` compatto nelle
  sezioni, `Chip` per gli stati, `money()` e `lib/format.ts` per importi e date, colori e caratteri
  di `layout.css`. Al più un pulsante primario per vista.
- **Prima quello che c'è da fare.** Ogni pagina parte dalle azioni in sospeso, poi lo stato, poi lo
  storico.
- **Stessa API.** Le pagine usano gli endpoint `/portal/*`, `/bookings`, `/bookable-spaces`; il
  pagamento resta `/portal/pay`, con carta o PayPal. Aggiunte all'API: `offer_id` nelle iscrizioni del
  portale (per legare iscrizione e addebiti) e `prices` nelle offerte (le voci obbligatorie, per il
  riepilogo dei costi).

## Navigazione

Struttura presa dalla reference scelta da Luca il 15/12/2026, nello stile del gestionale (carta e
scuro, Newsreader per i titoli, Source Sans per il resto). Le voci stanno in `nav.ts`:

| Voce | Pagina | Cosa |
|---|---|---|
| Panoramica | `/portale` | Tessere dei soci, tre numeri, da completare, prossimi appuntamenti, famiglia, invito al catalogo |
| La mia famiglia | `/portale/famiglia` | Le persone (ognuna apre la sua scheda), i loro dati, aggiungi un figlio, invita l'altro genitore |
| Attività disponibili | `/portale/attivita` | Il catalogo: attività aperte alle iscrizioni e spazi o eventi da prenotare, filtri per tipo e ricerca |
| Le mie attività | `/portale/agenda` | Calendario del mese (lezioni e prenotazioni) o elenco (iscrizioni e prenotazioni, le concluse chiuse in fondo) |
| Pagamenti | `/portale/pagamenti` | Tabella delle quote (da pagare, pagate, tutte) con il totale da pagare, ricevute per anno, 730 |
| Documenti | `/portale/documenti` | I documenti a scadenza di ogni persona |
| Comunicazioni | `/portale/comunicazioni` | Le comunicazioni ricevute (le stesse del campanello) |

Sul computer le voci sono un menu fisso a sinistra, con l'ente in cima e in fondo chi accede
(apre il Profilo); in alto a destra campanello e avatar. Sul telefono una barra fissa in basso
(icona + etichetta, 64 px, rispetta la zona sicura) con Home, Attività, Calendario, Pagamenti e
**Altro** (`/portale/altro`: famiglia, documenti, comunicazioni, i miei dati, profilo).

Restano raggiungibili `/portale/persona/[id]`, `/portale/iscrizioni/[id]`,
`/portale/prenotazioni/[id]`, `/portale/dati`, `/portale/profilo` e `/portale/730`. I vecchi
indirizzi portano alla pagina nuova: `/portale/iscrizioni` e `/portale/prenotazioni` a
`/portale/agenda?vista=elenco`, `/portale/iscrizione` a `/portale/attivita?tipo=corsi`,
`/portale/prenota` senza spazio a `/portale/attivita` (`/portale/prenota?spazio=…`, il link che
copia la segreteria, resta la prenotazione dello spazio). Le offerte del sito pubblico e del
widget aprono direttamente l'iscrizione a quell'attività.

## Selettore della famiglia

Se la famiglia ha più di una persona, sotto la barra in alto c'è una fila di pulsanti con foto e
nome («Tutti», «Luca», «Giulia», …), che scorre di lato sul telefono. La scelta vale per tutto il
portale (resta finché la scheda del browser è aperta): Panoramica, Le mie attività, Pagamenti e
Documenti mostrano solo quella persona, l'iscrizione e la prenotazione la propongono già scelta.

## Pagine

### Panoramica

1. «Ciao Luca» e una riga di spiegazione.
   Sotto, solo se c'è qualcosa, **In primo piano**: gli avvisi (tre righe e «Leggi tutto»), poi le
   attività e gli spazi o eventi che la segreteria ha messo in primo piano, come card del catalogo, in una fascia da bordo a bordo che li stacca dai dati della famiglia.
2. **Tre numeri**: prenotazioni attive, iscrizioni in corso, totale da pagare; ognuno apre la
   pagina che lo spiega.
3. **Da fare**: rate scadute o del prossimo mese (descrizione, persona, scadenza, importo,
   «Paga»), codici di condotta da accettare, lettere d'incarico da confermare, documenti scaduti o
   in scadenza, iscrizioni ferme per una firma. Vuota: «Tutto a posto».
4. **Prossimi appuntamenti**: le prossime quattro lezioni (dal registro, due settimane) e
   prenotazioni, con il giorno in un riquadro, persona e orario, «Corso» o «Prenotazione»;
   «Vedi calendario».
5. **La mia famiglia**: le persone con quante attività hanno in corso; «Gestisci».
6. **Scopri tutte le attività della stagione**: porta al catalogo.

Sul computer i blocchi 3–6 stanno su due colonne; sul telefono uno sotto l'altro, con i tre numeri
in fila.

### Attività disponibili

`/portale/attivita`: filtri a pillola («Tutte», «Corsi» e i tipi di spazio presenti, `?tipo=`) e
la ricerca; le voci come card su tre colonne: una fascia colorata con l'icona del tipo (le
attività non hanno foto), tipo (e «In primo piano»: queste vanno prima), nome, due righe di descrizione, date o luogo, «da 60 €» e
«Iscriviti» o «Prenota». L'ordine lo sceglie la segreteria trascinando le attività in Offerte, «Ordina»
(senza un ordine scelto, per nome). «da» è il minimo che si paga: costi obbligatori più la scelta obbligatoria
meno cara. Ogni offerta può mostrare un testo suo al posto del prezzo, o nasconderlo; il riepilogo
dell'iscrizione mostra sempre i costi.

### Iscrizione a un'attività

Una card del catalogo apre `/portale/iscrizione/[id]`: descrizione e l'iscrizione a passi, uno per volta, con «Avanti» e «Indietro»:

1. **Chi** — le persone che si possono iscrivere (già scelta quella del selettore).
2. **Scelte** — per ogni persona le opzioni dell'offerta, con i supplementi.
3. **Informative** — da leggere e accettare (le obbligatorie bloccano «Avanti»), e la
   dichiarazione dell'altro genitore.
4. **Riepilogo** — per ogni persona le voci di costo una per riga (le voci obbligatorie
   dell'offerta, ognuna è un addebito a sé, più i supplementi delle scelte) e il totale; sotto, il
   totale di tutti. Una riga dice che sconti e categorie si applicano alla conferma. «Conferma
   l'iscrizione».

Dopo la conferma: l'esito per persona (stato, importo vero) e «Vai ai pagamenti» / «Torna alla home».
Più persone si iscrivono insieme alla stessa attività; attività diverse si fanno una dopo l'altra.

```
Telefono: elenco                      Telefono: passo 4 di 4
┌──────────────────────────┐          ┌──────────────────────────┐
│ Iscrivi                  │          │ ‹ Iscrivi                │
│ [🔍 Cerca un'attività   ]│          │ Nuoto ragazzi            │
│ ┌ Nuoto ragazzi ────────┐│          │ ● ● ● ●  Riepilogo       │
│ │ set–giu · da 240 €    ││          │ ┌ Giulia ──────────────┐ │
│ │ Due lezioni a setti…  ││          │ │ Quota associativa 20€│ │
│ └───────────────────────┘│          │ │ Corso       220,00 € │ │
│ ┌ Chitarra ─────────────┐│          │ │ Martedì 17:00  +0 €  │ │
│ │ ott–mag · da 300 €    ││          │ │ Totale      240,00 € │ │
│ └───────────────────────┘│          │ └──────────────────────┘ │
│                          │          │ Totale        240,00 €   │
│                          │          │ [ Conferma l'iscrizione ]│
│                          │          │ [       Indietro        ]│
└──────────────────────────┘          └──────────────────────────┘
```

### Prenotazione di uno spazio

Una card del catalogo apre
`/portale/prenota?spazio=<codice>` (lo stesso link che la segreteria copia): la prenotazione in tre
passi visibili uno sotto l'altro — **Quando** (giorno e orario), **Chi** (persona, tariffe o
numero di persone, compagni, modulo), **Pagamento** (carnet, metodo) — e il riepilogo (orario
scelto e persone) col pulsante. Il prezzo si vede su ogni orario, nella scelta del turno. Dopo
«Prenota» si apre il dettaglio della prenotazione (o il pagamento, se è trattenuta).

### Le mie attività

`/portale/agenda`, con due viste (`?vista=elenco`):

- **Calendario**: il mese (`?mese=AAAA-MM`, frecce per cambiarlo) con un puntino per ogni persona
  impegnata quel giorno, nel suo colore; accanto i prossimi appuntamenti del mese o, toccato un
  giorno, quelli del giorno; sotto la legenda delle persone. Gli appuntamenti sono le lezioni del
  registro (non annullate, aprono l'iscrizione) e le prenotazioni valide (aprono la prenotazione).
- **Elenco**: card **In corso** (iscrizioni, con scelte, stato e «Da pagare …» o «Pagato») e **In
  programma** (prenotazioni valide e non finite, dalla più vicina, con stato, giorno, persone e
  importo); chiuse in fondo **Concluse** (iscrizioni ritirate, trasferite, respinte), **Passate**
  e **Annullate e rifiutate**.

«Nuova attività» porta al catalogo. Il selettore della famiglia filtra entrambe le viste.

### Dettaglio di una prenotazione

`/portale/prenotazioni/[id]`: lo stato con cosa vuol dire, quando, dove (con «Indicazioni» sulla
mappa), per chi, persone, codice; «Aggiungi al calendario» (file .ics fatto nel browser); il QR
dell'ingresso; tariffe, risposte al modulo con le etichette, partecipanti e quote dei compagni;
il pagamento (importo, pagato, da pagare, incassi con la ricevuta da scaricare, «Paga ora» con i
metodi attivi per lo spazio); **Cambi e annullamento** con le regole dello spazio (fino a quando si
annulla o si cambia data), «Cambia data», «Prendi il posto» dalla lista d'attesa e «Annulla la
prenotazione», che chiede conferma dicendo cosa succede (il posto si libera, il già pagato si
rimborsa o resta a credito, il dovuto non lo è più, l'ingresso del carnet torna, le quote degli
altri si annullano). Oltre il limite il pulsante resta spento con la data e chi contattare. Le
azioni sono quelle della pagina del link dell'email (`/prenotazione/[codice]`), dallo stesso
componente.

### Dettaglio di un'iscrizione

`/portale/iscrizioni/[id]`: lo stato con cosa vuol dire,
per chi, scelte, data; le rate con scadenza e stato, «Paga ora» per quelle aperte, gli incassi con
la ricevuta; le lezioni dei prossimi 30 giorni col collegamento al registro. Ritiro e cambi di
scelta restano alla segreteria, e la pagina lo dice. L'avviso d'assenza dal registro ora chiede
conferma (dal portale non si ritira).

```
┌──────────────────────────┐
│ ‹ Prenota                │
│ Campo da tennis 1        │
│ 1 Quando                 │
│ [ sab 19/12/2026      ▾] │
│ (09:00 12€)(10:00 12€)…  │
│ 2 Chi                    │
│ [ Luca Rossi          ▾] │
│ 3 Pagamento              │
│ (•) Carta ( ) PayPal …   │
│ sab 19/12 10:00 Pers.: 2 │
│ [   Prenota e paga     ] │
└──────────────────────────┘
```

### Pagamenti

`/portale/pagamenti`:

1. **Quote**: tre schede, «Da pagare», «Pagati», «Tutti», col numero. Una tabella con casella,
   attività o causale (con «rata 2 di 3» se l'addebito ne ha più d'una), beneficiario (avatar),
   scadenza, importo e stato («Da pagare», «Scaduta», «Pagato»); sul telefono ogni riga va su due
   righe. Sono già scelte le scadute e quelle del prossimo mese. Sotto, fissa sopra la barra sul
   telefono, la riga «2 selezionati · Totale da pagare: 85,00 €» con «Paga ora» (Stripe).
2. **Ricevute**: raggruppate per anno, la più recente in alto; ogni riga importo, data, persona e
   «Scarica» (ricevuta, nota di credito).
3. **Riepilogo per il 730**: collegamento a `/portale/730`.

### La mia famiglia

`/portale/famiglia`: una riga per persona (avatar, nome, «Tu» o «Tuo figlio o tua figlia», quante
attività ha in corso) che apre la sua scheda, con sotto il collegamento ai suoi dati; in fondo
«Aggiungi un figlio» e «Invita l'altro genitore». Accanto, una card che spiega cosa si fa da qui.

### Documenti e Comunicazioni

`/portale/documenti`: una card per persona (`person-documents.svelte`), la stessa della sua scheda:
prima i documenti emessi dalla segreteria, poi quelli a scadenza, con «Registra un documento» accanto
al titolo del gruppo. Le righe sono tutte uguali (`document-row.svelte`): nome e dettagli, uno stato
solo, il più urgente (scaduto, in scadenza, da verificare, valido), un'azione visibile («Apri», o
«Firma» / «Allega file» se manca qualcosa) e il menu ⋯ con «Scarica» e «Sostituisci file». `/portale/comunicazioni`: le comunicazioni ricevute, dalla più recente,
con le nuove evidenziate; aprirla le segna come viste, come il campanello.

### Profilo

`/portale/profilo` (dall'avatar in alto o da chi accede in fondo al menu): in cima «I miei dati»,
poi le card che c'erano in home: richieste di attestati, prestiti,
incarichi (per chi collabora), segnalazioni (tutela), preferenze delle comunicazioni; in fondo
«Esci».

### I miei dati

`/portale/dati?persona=…` (di serie chi accede; un selettore per sé e i figli): anagrafica da
leggere («per correggerla chiedi alla segreteria»), contatti (principali e altri: aggiungi,
modifica, togli, rendi principale), indirizzo, consensi con stato, data e storico (i facoltativi
con l'interruttore, gli obbligatori si danno ma si revocano solo in segreteria); per sé anche
«Accesso»: email di accesso, lingua, reimposta la password, preferenze delle comunicazioni.
Contatti e indirizzo di un figlio solo per chi può iscriverlo; i suoi consensi solo per il tutore
che firma. Ogni persona della famiglia ha il suo collegamento.

### Rivedi i tuoi dati

`/portale/revisione`: chi accede ci finisce da ogni pagina del portale (il layout chiede
`GET /portal/review`) finché c'è qualcosa da rivedere, per sé o per i figli di cui firma:
un consenso di sé mai dato, un'informativa con una versione nuova rispetto all'ultimo atto, un
consenso dato dal tutore da confermare da maggiorenne, o una richiesta della segreteria
(`data_review_request`, dalla scheda della persona o in blocco, con un motivo che il portale
mostra). Una persona alla volta: il motivo, il modulo di «I miei dati › Modifica» se c'è una
richiesta e chi accede può modificare i dati, i consensi da dare (gli obbligatori con «Ho letto
e acconsento», i facoltativi sì o no). «Conferma» salva anche senza modifiche, registra i
consensi (canale `online`) e chiude le richieste aperte; «Esci» al posto di «Annulla».

### Scheda di una persona

`/portale/persona/[id]`: percorso «Profilo › Nome» (nel menu accende «La mia famiglia»), foto, tessera con QR, iscrizioni, registro
(lezioni, assenze, recuperi), documenti a scadenza (con «Registra il documento»), e un
collegamento a Pagamenti per quella persona. **Storico da socio** (`#socio`, aperto anche dalla tessera in
Panoramica): lo stato di oggi, le quote periodo per periodo (pagata, da pagare, esente, registrata) e gli
stati nel tempo. Motivi e delibere restano alla segreteria.

## Dalla prova completa del 15/12/2026

- I documenti che aspettano la mia firma stanno in «Da fare» nella Panoramica.
- Il testo di un'informativa chiuso si apre da un pulsante visibile (`notice-fold.svelte`), uguale
  in iscrizione e prenotazione.
- Una prenotazione annullata mostra ancora il pagamento e la ricevuta.
- Salvando o annullando, i moduli ripartono dai dati salvati.

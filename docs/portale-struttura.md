# Struttura del portale delle famiglie

Il portale (`web/src/routes/portale/`) è l'area personale di soci e famiglie: chi accede vede sé e
i minori di cui è tutore (`/portal/family`). Si usa soprattutto dal telefono: questa pagina fissa
come è fatto, perché resti coerente con il gestionale (carta, card bianche, stessi componenti)
senza diventarne una copia da scrivania.

## Regole

- **Telefono prima di tutto.** Una colonna, larghezza massima 48 rem sul computer; ogni cosa che
  si tocca è alta almeno 44 px (`min-h-11`), pulsanti principali a tutta larghezza sul telefono.
- **Testi semplici.** Frasi brevi, verbo + oggetto («Paga 120 €», «Iscrivi a un corso»), niente
  gergo della segreteria (addebito, rata → «da pagare», «scade il»).
- **Stessi mattoni del gestionale.** Card bianche (`PageSection`), `EmptyState` compatto nelle
  sezioni, `Chip` per gli stati, `money()` e `lib/format.ts` per importi e date, colori e caratteri
  di `layout.css`. Al più un pulsante primario per vista.
- **Prima quello che c'è da fare.** Ogni pagina parte dalle azioni in sospeso, poi lo stato, poi lo
  storico.
- **Stessa API.** Le pagine usano gli endpoint `/portal/*`, `/bookings`, `/bookable-spaces`; il
  pagamento resta `/portal/pay` → Stripe. Aggiunte all'API: `offer_id` nelle iscrizioni del
  portale (per legare iscrizione e addebiti) e `prices` nelle offerte (le voci obbligatorie, per il
  riepilogo dei costi).

## Navigazione

Cinque voci, le stesse ovunque:

| Voce | Pagina | Cosa |
|---|---|---|
| Home | `/portale` | Da fare, iscrizioni attive, prossime prenotazioni |
| Iscrivi | `/portale/iscrizione` | Le attività aperte, poi l'iscrizione a passi |
| Prenota | `/portale/prenota` | Gli spazi prenotabili, le mie prenotazioni |
| Pagamenti | `/portale/pagamenti` | Da pagare, ricevute per anno, detrazioni 730 |
| Profilo | `/portale/profilo` | Famiglia, richieste, prestiti, incarichi, preferenze, esci |

Sul telefono le voci sono una barra fissa in basso (icona + etichetta, 64 px, rispetta la zona
sicura dello schermo); sul computer stanno nella barra in alto, accanto al nome dell'ente e al
campanello. Restano raggiungibili anche `/portale/persona/[id]` (scheda di una persona: tessera,
iscrizioni, registro, documenti) e `/portale/730`; i link diretti già distribuiti
(`/portale/prenota?spazio=…`, `/portale/iscrizione`) continuano a funzionare.

## Selettore della famiglia

Se la famiglia ha più di una persona, sotto la barra in alto c'è una fila di pulsanti con foto e
nome («Tutti», «Luca», «Giulia», …), che scorre di lato sul telefono. La scelta vale per tutto il
portale (resta finché la scheda del browser è aperta): Home e Pagamenti mostrano solo quella
persona, Iscrivi e Prenota la propongono già scelta.

## Pagine

### Home

1. «Ciao Luca» e una riga di spiegazione.
2. **Da fare**: rate scadute o in scadenza (descrizione, persona, scadenza, importo, «Paga»),
   codici di condotta da accettare, lettere d'incarico da confermare, documenti scaduti o in
   scadenza (certificato medico), iscrizioni ferme per una firma o un pagamento. Vuota: «Non c'è
   niente da fare».
3. **Iscrizioni**: una card per iscrizione in corso, con persona, attività, scelte (giorno, orario,
   insegnante quando sono scelte dell'offerta), prossima lezione dal registro (due settimane),
   stato e stato dei pagamenti («Pagato», «Da pagare 120 €», dagli addebiti con la stessa
   offerta). Vuota: «Iscrivi a un corso». L'insegnante e l'orario fisso del corso non ci sono:
   l'API del portale non li dà.
4. **Prossime prenotazioni**: le prossime tre, con «Vedi tutte» e «Prenota».

```
Telefono                                Computer
┌──────────────────────────┐            ┌──────────────────────────────────────────────────────┐
│ ASD Esempio          🔔  │            │ ASD Esempio   Home Iscrivi Prenota Pagamenti Profilo 🔔│
├──────────────────────────┤            ├──────────────────────────────────────────────────────┤
│ (Tutti)(👤Luca)(👤Giulia)→│            │ (Tutti) (👤 Luca) (👤 Giulia)                          │
│                          │            │                                                      │
│ Ciao Luca                │            │ Ciao Luca                                            │
│ Cosa c'è da fare oggi.   │            │ ┌ Da fare ───────────────────────────────── 2 ┐      │
│ ┌ Da fare ─────────── 2 ┐│            │ │ Quota nuoto · Giulia · scade 15/12  80 € [Paga]│   │
│ │ Quota nuoto · Giulia  ││            │ │ Certificato medico · Giulia · scaduto  [Apri] │    │
│ │ scade 15/12     80 €  ││            │ └───────────────────────────────────────────────┘    │
│ │ [       Paga        ] ││            │ Iscrizioni                                           │
│ │ Certificato medico    ││            │ ┌ Nuoto ──────────────┐ ┌ Chitarra ────────────┐     │
│ │ scaduto        [Apri] ││            │ │ Giulia · Attiva     │ │ Luca · Attiva        │     │
│ └───────────────────────┘│            │ │ Mar 17:00           │ │ Prossima: gio 18:30  │     │
│ Iscrizioni               │            │ │ Da pagare 80 €      │ │ Pagato               │     │
│ ┌ Nuoto ── Giulia ──────┐│            │ └─────────────────────┘ └──────────────────────┘     │
│ │ Mar 17:00 · Attiva    ││            │ ┌ Prossime prenotazioni ────────────── [Prenota] ┐   │
│ │ Prossima: mar 15 dic  ││            │ │ Campo 1 · sab 19 dic 10:00 · Luca · Confermata│    │
│ │ Da pagare 80 €        ││            │ └───────────────────────────────────────────────┘    │
│ └───────────────────────┘│            └──────────────────────────────────────────────────────┘
│ Prossime prenotazioni    │
├──────────────────────────┤
│ ⌂Home ✎Iscrivi ◷Prenota  │
│ €Pagamenti ☺Profilo      │
└──────────────────────────┘
```

### Iscrivi

`/portale/iscrizione`: le attività aperte come card (nome, date, «da 120 €», due righe di
descrizione), con la ricerca per nome sopra. Una card apre `/portale/iscrizione/[id]`: descrizione e
l'iscrizione a passi, uno per volta, con «Avanti» e «Indietro»:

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

### Prenota

`/portale/prenota`: gli spazi come card (nome, tipo, luogo, descrizione), con il filtro per tipo
quando ce n'è più d'uno; sotto, «Le mie prenotazioni» con «Paga» e «Annulla». Una card apre
`/portale/prenota?spazio=<codice>` (lo stesso link che la segreteria copia): la prenotazione in tre
passi visibili uno sotto l'altro — **Quando** (giorno e orario), **Chi** (persona, tariffe o
numero di persone, compagni, modulo), **Pagamento** (carnet, metodo) — e il riepilogo (orario
scelto e persone) col pulsante. Il prezzo si vede su ogni orario, nella scelta del turno.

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
│ (•) Online  ( ) In sede  │
│ sab 19/12 10:00 Pers.: 2 │
│ [   Prenota e paga     ] │
└──────────────────────────┘
```

### Pagamenti

`/portale/pagamenti`:

1. **Da pagare**: le rate aperte della persona scelta (o di tutti), dalla più vicina, con casella;
   scadute in evidenza. In fondo, fisso sul telefono, «Paga 200 €» (Stripe).
2. **Ricevute**: raggruppate per anno, la più recente in alto; ogni riga importo, data, persona e
   «Scarica» (ricevuta, nota di credito).
3. **Detrazioni 730**: collegamento a `/portale/730`, dove l'anno si sceglie con tre pulsanti e
   ogni riga (beneficiario, importo detraibile, ricevute) è una card.

```
Telefono                               Computer
┌──────────────────────────┐           ┌─────────────────────────────────────────────┐
│ Pagamenti                │           │ Pagamenti                                   │
│ ┌ Da pagare ─────────── ┐│           │ ┌ Da pagare ───────────────────────────────┐│
│ │ ☑ Nuoto · Giulia      ││           │ │ ☑ Nuoto · Giulia · scade 15/12     80,00 ││
│ │   scade 15/12   80 €  ││           │ │ ☑ Chitarra · Luca · scade 10/01   120,00 ││
│ │ ☑ Chitarra · Luca     ││           │ │                      [ Paga 200,00 € ]   ││
│ │   scade 10/01  120 €  ││           │ └──────────────────────────────────────────┘│
│ └───────────────────────┘│           │ ┌ Ricevute ────────────────────────────────┐│
│ ┌ Ricevute ─────────────┐│           │ │ 2026                                     ││
│ │ 2026                  ││           │ │ 80,00 € · 12/10 · Giulia  [Ricevuta 12]  ││
│ │ 80 € · 12/10 [Scarica]││           │ └──────────────────────────────────────────┘│
│ └───────────────────────┘│           │ ┌ Detrazioni 730 ──────────── [Apri] ──────┐│
│ [    Paga 200,00 €     ] │           │ └──────────────────────────────────────────┘│
├──────────────────────────┤           └─────────────────────────────────────────────┘
│ ⌂  ✎  ◷  €  ☺            │
└──────────────────────────┘
```

### Profilo

`/portale/profilo`: **Famiglia** (le persone, ognuna apre la sua scheda; «Aggiungi un figlio»,
«Invita l'altro genitore»), poi le card che c'erano in home: richieste di attestati, prestiti,
incarichi (per chi collabora), segnalazioni (tutela), preferenze delle comunicazioni; in fondo
«Esci».

### Scheda di una persona

`/portale/persona/[id]`: percorso «Profilo › Nome», foto, tessera con QR, iscrizioni, registro
(lezioni, assenze, recuperi), documenti a scadenza (con «Registra il documento»), e un
collegamento a Pagamenti per quella persona.

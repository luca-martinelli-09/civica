# Censimento: modifica ed eliminazione (16/12/2026)

Regola: tutto ciò che la segreteria crea si modifica con lo stesso form della creazione e si
elimina. Se altri dati lo usano, l'eliminazione è rifiutata (409) e il messaggio dice cosa lo blocca
e cosa fare al suo posto. Chi può creare può anche modificare ed eliminare.

Metodo: le rotte di `src/routes/api.rs` che hanno `store` ma non `update` o `destroy`, i vincoli
`references` del database (chi blocca, chi va a cascata) e i menu di riga delle pagine.

## Da completare

`M` = manca la modifica, `E` = manca l'eliminazione.

| Voce | Manca | Cosa blocca l'eliminazione |
| --- | --- | --- |
| Stagioni | E | attività, quote, tessere |
| Spazi | E | prenotazioni, lezioni, chiusure, sottospazi, ingressi registrati |
| Sezioni | E | attività, spazi, beni, persone, quote, gruppi, ruoli assegnati |
| Tipi di sezione | M E | sezioni di quel tipo |
| Tipi di attività | E | attività di quel tipo |
| Tipi di rapporto | E | rapporti di persone |
| Tipi di relazione | M E | relazioni di persone o organizzazioni |
| Tipi di documento | E | documenti caricati, regole che lo nominano; non quelli di sistema |
| Tipi di socio | E | soci, domande, periodi, prezzi |
| Entità giuridiche | E | qualunque dato dell'entità, anche i conti PayPal e Stripe |
| Giorni di chiusura | M | – |
| Elenchi di opzioni | E | campi, gruppi, categorie di beni |
| Campi personalizzati | E | valori già scritti, regole che lo nominano |
| Gruppi di campi | M (nome) E | campi nel gruppo |
| Ruoli | E | assegnazioni, note riservate al ruolo; non quelli di sistema |
| Finalità di consenso | E | informative; non quelle di sistema |
| Informative | E | già pubblicata |
| Codici di condotta | M E | accettazioni |
| Webhook in uscita | E | – (se ne va anche il registro delle consegne) |
| Controlli di coerenza | E | – |
| Modelli di esportazione | E | – (se ne va anche l'elenco degli invii) |
| Modelli di documento | E | documenti emessi, altri modelli che lo estendono; non quelli di sistema |
| Gruppi stabili | E | componenti, anche passati, e ruoli assegnati |
| Componenti di un gruppo | M E | – |
| Relazioni di una persona | M E | – |
| Relazioni fra organizzazioni | M E | – |
| Rapporti di una persona | M E | – (se ne va anche il consenso dei tutori a quel rapporto) |
| Organi | E | cariche, anche passate |
| Cariche | M E | – (si tolgono anche i ruoli del gestionale che dava) |
| Tag dei movimenti | E | elementi etichettati |
| Centri di costo | M E | movimenti, rendiconti |
| Conti di cassa e banca | E | movimenti |
| Preventivi | E | non più aperto, o già inviato |
| Pratiche | E | – (va nel cestino: la riga resta) |
| Progetti | E | cose da fare |
| Attività (offerte) | E | iscrizioni, lezioni, infortuni, ruoli assegnati, uso come extra |
| Orari di un'attività | M | – |
| Beni | E | prestiti, manutenzioni, giri di inventario |
| Manutenzioni di un bene | M E | – |
| Giri di inventario | M E | giro chiuso |
| Chiusure di uno spazio | M | – |

## Esclusi: hanno già il loro annullamento, o la legge non lo permette

| Voce | Perché |
| --- | --- |
| Fatture e documenti fiscali | emessi: si correggono con la nota di credito |
| Incassi, ricevute, rimborsi | si annullano (storno) e la traccia resta |
| Distinte di pagamento | sono ordini già passati alla banca |
| Soci e libro soci | delibere e ratifiche: recesso, decadenza, esclusione |
| Documenti emessi o firmati | fanno fede: se ne emette un altro |
| Consensi | prova del consenso: si revoca |
| Chiusure di cassa, saldi di credito | scritture: si correggono con un'altra scrittura |
| Registro delle modifiche | è la traccia |
| Import e unioni di doppioni | hanno «Annulla» |
| Chiavi API, accessi temporanei agli ingressi | si revocano: resta scritto chi poteva entrare |
| Sessioni, account, 2FA, passkey | hanno le loro pagine |
| Email inviate | partite |
| Tutele | chi era tutore e con quali permessi deve restare: si modificano e si chiudono con un motivo |
| Assegnazioni di ruolo | chi poteva vedere cosa deve restare: si chiudono |
| Prenotazioni, quote, iscrizioni | si modificano e si annullano; l'annullamento libera posto e quote |
| Prestiti | si registra il rientro |
| Donazioni | sono incassi |
| Segnalazioni di tutela | obbligo di conservazione |
